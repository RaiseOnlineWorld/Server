//! Argon2id password hashing (spec §6.4, R-RUST-6, R-SEC-1).
//!
//! Hashing and verifying cost tens of milliseconds of CPU and 19 MiB of memory each, so both run on
//! the blocking thread pool (never on a runtime worker) behind a [`Semaphore`] that bounds how many
//! run at once. Parameters are pinned here (Argon2id, version 0x13, m = 19 MiB, t = 2, p = 1): our
//! design choice, see `docs/phase-1/guessed-values.md`.
//!
//! Neither a password nor a hash is ever written to a log or an error text; [`PasswordHash`]'s
//! `Debug` prints no hash, and the copy of a password a job works on is wiped when the job ends.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use argon2::password_hash::phc::PasswordHash as PhcHash;
use argon2::password_hash::{PasswordHasher as _, PasswordVerifier};
use argon2::{Algorithm, Argon2, Params, Version};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, TryAcquireError};
use zeroize::Zeroizing;

/// Every stored hash starts with this; the `account_password_hash_check` constraint requires it.
const HASH_PREFIX: &str = "$argon2id$";

/// A PHC-format Argon2id hash. Can only be built from a string that starts with `$argon2id$`, so a
/// readable password cannot be stored by mistake (the table has the same CHECK).
#[derive(Clone, PartialEq, Eq)]
pub struct PasswordHash(String);

impl PasswordHash {
    /// `Err(NotArgon2id)` for anything that does not start with `$argon2id$`.
    pub fn new(hash: impl Into<String>) -> Result<Self, PasswordError> {
        let hash = hash.into();
        if hash.starts_with(HASH_PREFIX) {
            Ok(Self(hash))
        } else {
            Err(PasswordError::NotArgon2id)
        }
    }

    /// The PHC string, for the database only.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for PasswordHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PasswordHash(<argon2id>)")
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PasswordError {
    #[error("a password hash must be an Argon2id PHC string")]
    NotArgon2id,
    /// The stored hash cannot be parsed as a PHC string.
    #[error("the stored password hash is malformed")]
    Malformed,
    #[error("password hashing failed")]
    Hashing,
    /// The limiter was closed (server shutdown) or the blocking task died.
    #[error("the password hashing service is shut down")]
    Unavailable,
    /// As many callers wait for a permit as may.
    #[error("too many password hashes are waiting")]
    Busy,
}

/// Callers that may wait for a permit; the next one gets [`PasswordError::Busy`] at once, so a flood of
/// logins costs a bounded wait and not everybody's timeout. 256 (guessed): with eight permits and 50 ms
/// a hash the last one waits under two seconds.
pub const MAX_WAITING_HASHES: usize = 256;

/// [`run_with`] with a permit of `limiter`, however many wait for one.
#[cfg(test)]
async fn run_limited<T, F>(limiter: &Arc<Semaphore>, job: F) -> Result<T, PasswordError>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    let queue = Semaphore::new(Semaphore::MAX_PERMITS);
    run_with(permit(limiter, &queue).await?, job).await
}

/// A permit of `limiter`; a caller that has to wait for it takes a place of `queue` meanwhile.
async fn permit(
    limiter: &Arc<Semaphore>,
    queue: &Semaphore,
) -> Result<OwnedSemaphorePermit, PasswordError> {
    match Arc::clone(limiter).try_acquire_owned() {
        Ok(permit) => return Ok(permit),
        Err(TryAcquireError::Closed) => return Err(PasswordError::Unavailable),
        Err(TryAcquireError::NoPermits) => {}
    }
    let _waiting = queue.try_acquire().map_err(|_| PasswordError::Busy)?;
    Arc::clone(limiter)
        .acquire_owned()
        .await
        .map_err(|_| PasswordError::Unavailable)
}

/// Runs `job` on the blocking pool; the permit moves into the closure, so it is released when the
/// job ends and not when the caller stops waiting. A caller that is dropped mid-hash (a closed
/// connection, a timeout) therefore cannot let more than the permitted number of jobs run.
async fn run_with<T, F>(permit: OwnedSemaphorePermit, job: F) -> Result<T, PasswordError>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        job()
    })
    .await
    .map_err(|_| PasswordError::Unavailable)
}

/// Memory cost of new hashes in KiB: 19 MiB.
const M_COST_KIB: u32 = 19 * 1024;
/// Passes over the memory.
const T_COST: u32 = 2;
/// Lanes.
const P_COST: u32 = 1;

/// The memory (KiB) and time cost of new hashes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cost {
    m_cost_kib: u32,
    t_cost: u32,
}

/// The pinned cost. It is our own design choice (the OWASP minimum for Argon2id, equal to the
/// defaults of `argon2` 0.6) and stated here so that a crate upgrade cannot change it silently.
const PINNED: Cost = Cost {
    m_cost_kib: M_COST_KIB,
    t_cost: T_COST,
};

/// The least cost Argon2 accepts (8 KiB per lane, one pass): for tests whose deadlines must not
/// depend on the pinned cost in a debug build under parallel load (G-Q-62). Never in production.
#[cfg(feature = "test-support")]
const TEST_COST: Cost = Cost {
    m_cost_kib: 8 * P_COST,
    t_cost: 1,
};

/// Argon2id with `cost`. Existing hashes keep verifying whatever the cost: the parameters of a hash
/// are part of its PHC string, and verification takes them from there.
fn argon2(cost: Cost) -> Result<Argon2<'static>, PasswordError> {
    let params = Params::new(cost.m_cost_kib, cost.t_cost, P_COST, None)
        .map_err(|_| PasswordError::Hashing)?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// Hashes and verifies passwords, at most `permits` at a time.
///
/// R-ARCH-8 exception: the salt of a new hash comes from the operating system's random generator
/// (the `argon2` crate's `getrandom`), not from an injected RNG. A salt must be unpredictable, so a
/// seeded generator would be wrong here; tests check only that two hashes of one password differ.
#[derive(Debug, Clone)]
pub struct PasswordHasher {
    limiter: Arc<Semaphore>,
    queue: Arc<Semaphore>,
    runs: Arc<AtomicU64>,
    cost: Cost,
}

impl PasswordHasher {
    /// A hasher that runs at most `permits` hashes or verifications at once.
    pub fn new(permits: usize) -> Self {
        Self::with_limiter(Arc::new(Semaphore::new(permits)))
    }

    /// A hasher that shares `limiter` (for example with another hasher).
    pub fn with_limiter(limiter: Arc<Semaphore>) -> Self {
        Self::built(limiter, PINNED)
    }

    fn built(limiter: Arc<Semaphore>, cost: Cost) -> Self {
        Self {
            limiter,
            queue: Arc::new(Semaphore::new(MAX_WAITING_HASHES)),
            runs: Arc::default(),
            cost,
        }
    }

    /// The hasher with room for `waiting` callers in place of [`MAX_WAITING_HASHES`].
    #[must_use]
    pub fn with_queue(self, waiting: usize) -> Self {
        Self {
            queue: Arc::new(Semaphore::new(waiting)),
            ..self
        }
    }

    /// The Argon2 runs so far, of every clone: hashes, verifications and [`PasswordHasher::spend`].
    pub fn runs(&self) -> u64 {
        self.runs.load(Ordering::Relaxed)
    }

    /// Runs one Argon2 `job` under a permit.
    async fn run<T, F>(&self, job: F) -> Result<T, PasswordError>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        let permit = permit(&self.limiter, &self.queue).await?;
        let runs = Arc::clone(&self.runs);
        run_with(permit, move || {
            runs.fetch_add(1, Ordering::Relaxed);
            job()
        })
        .await
    }

    /// The work of a verification for a login whose name has no account, so that the time of the answer
    /// does not tell which names exist.
    ///
    /// # Errors
    /// As [`PasswordHasher::hash`].
    pub async fn spend(&self, pw: &str) -> Result<(), PasswordError> {
        self.hash(pw).await.map(|_| ())
    }

    /// A hasher whose new hashes have the least cost Argon2 accepts (m = 8 KiB, t = 1), for tests
    /// that time a request around hashing (G-Q-62). Its hashes are still Argon2id PHC strings and
    /// any hasher verifies them.
    #[cfg(feature = "test-support")]
    pub fn for_tests(permits: usize) -> Self {
        Self::built(Arc::new(Semaphore::new(permits)), TEST_COST)
    }

    /// Hashes `pw` with a fresh random salt.
    pub async fn hash(&self, pw: &str) -> Result<PasswordHash, PasswordError> {
        let pw = Zeroizing::new(pw.to_owned());
        let cost = self.cost;
        let hashed = self
            .run(move || {
                argon2(cost)?
                    .hash_password(pw.as_bytes())
                    .map(|h| h.to_string())
                    .map_err(|_| PasswordError::Hashing)
            })
            .await??;
        PasswordHash::new(hashed)
    }

    /// `Ok(false)` for a wrong password; `Err` only when the hash itself is unusable.
    pub async fn verify(&self, pw: &str, hash: &PasswordHash) -> Result<bool, PasswordError> {
        let pw = Zeroizing::new(pw.to_owned());
        let hash = hash.0.clone();
        self.run(move || {
            let parsed = PhcHash::new(&hash).map_err(|_| PasswordError::Malformed)?;
            // the cost of the stored hash applies (its PHC parameters), not the hasher's
            Ok(argon2(PINNED)?
                .verify_password(pw.as_bytes(), &parsed)
                .is_ok())
        })
        .await?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;
    use tokio::time::timeout;

    const FIXTURE: &str = "$argon2id$v=19$m=1,t=1,p=1$c2FsdA$aGFzaA";

    #[test]
    fn readable_password_cannot_be_stored() {
        assert_eq!(PasswordHash::new("plain"), Err(PasswordError::NotArgon2id));
        assert_eq!(PasswordHash::new(""), Err(PasswordError::NotArgon2id));
        assert!(PasswordHash::new(FIXTURE).is_ok());
    }

    #[test]
    fn debug_output_never_shows_the_hash() {
        let hash = PasswordHash::new(FIXTURE).unwrap();
        assert!(!format!("{hash:?}").contains("c2FsdA"));
    }

    #[tokio::test]
    async fn hash_verifies_only_the_right_password_and_salts_differ() {
        let hasher = PasswordHasher::new(2);
        let a = hasher.hash("correct horse").await.unwrap();
        let b = hasher.hash("correct horse").await.unwrap();
        assert!(a.as_str().starts_with("$argon2id$"));
        assert_ne!(a, b, "every hash has its own salt");
        assert!(hasher.verify("correct horse", &a).await.unwrap());
        assert!(!hasher.verify("correct horsf", &a).await.unwrap());
        assert!(!hasher.verify("", &a).await.unwrap());
    }

    #[tokio::test]
    async fn new_hashes_carry_the_pinned_parameters() {
        let hash = PasswordHasher::new(1).hash("x").await.unwrap();
        assert!(
            hash.as_str().starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
            "{}",
            hash.as_str()
                .split('$')
                .take(4)
                .collect::<Vec<_>>()
                .join("$")
        );
    }

    #[cfg(feature = "test-support")]
    #[tokio::test]
    async fn test_hashes_have_the_least_cost_and_every_hasher_verifies_every_hash() {
        // G-Q-62: the login tests time requests around hashing; the cost of the stored hash
        // decides the verification, so a test hash is cheap and a pinned hash keeps its cost.
        let cheap = PasswordHasher::for_tests(1).hash("pw").await.unwrap();
        assert!(
            cheap.as_str().starts_with("$argon2id$v=19$m=8,t=1,p=1$"),
            "{}",
            cheap
                .as_str()
                .split('$')
                .take(4)
                .collect::<Vec<_>>()
                .join("$")
        );
        let pinned = PasswordHasher::new(1).hash("pw").await.unwrap();
        for (hasher, hash) in [
            (PasswordHasher::new(1), &cheap),
            (PasswordHasher::for_tests(1), &pinned),
        ] {
            assert!(hasher.verify("pw", hash).await.unwrap());
            assert!(!hasher.verify("other", hash).await.unwrap());
        }
    }

    #[tokio::test]
    async fn malformed_stored_hash_is_an_error_not_a_mismatch() {
        let bad = PasswordHash::new("$argon2id$garbage").unwrap();
        assert_eq!(
            PasswordHasher::new(1).verify("x", &bad).await,
            Err(PasswordError::Malformed)
        );
    }

    #[tokio::test]
    async fn closed_limiter_is_reported() {
        let limiter = Arc::new(Semaphore::new(1));
        limiter.close();
        assert_eq!(
            PasswordHasher::with_limiter(limiter)
                .hash("x")
                .await
                .unwrap_err(),
            PasswordError::Unavailable
        );
    }

    /// The caller after the last waiting place is refused at once; a waiting one that gives up leaves
    /// its place.
    #[tokio::test]
    async fn a_full_hash_queue_refuses_at_once() {
        let hasher = PasswordHasher::with_limiter(Arc::new(Semaphore::new(0))).with_queue(1);
        let waiting = tokio::spawn({
            let hasher = hasher.clone();
            async move { hasher.hash("first").await }
        });
        while hasher.queue.available_permits() > 0 {
            tokio::task::yield_now().await;
        }
        let hash = PasswordHash::new(FIXTURE).unwrap();
        assert_eq!(hasher.verify("x", &hash).await, Err(PasswordError::Busy));
        assert_eq!(hasher.spend("x").await, Err(PasswordError::Busy));
        waiting.abort();
        assert!(waiting.await.unwrap_err().is_cancelled());
        assert_eq!(hasher.queue.available_permits(), 1);
        assert_eq!(hasher.runs(), 0);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn hashing_runs_off_the_runtime_and_is_bounded() {
        const JOBS: usize = 8;
        const PERMITS: usize = 2;
        let limiter = Arc::new(Semaphore::new(PERMITS));
        let running = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        // Every job waits for a partner, so two jobs are certainly inside at the same moment; a
        // limiter that let only one in would hang (caught by the timeout), one that let three in
        // would show a peak of three.
        let pair = Arc::new(Barrier::new(PERMITS));
        let runtime_thread = std::thread::current().id();

        let mut tasks = Vec::new();
        for _ in 0..JOBS {
            let (limiter, running, peak, pair) =
                (limiter.clone(), running.clone(), peak.clone(), pair.clone());
            tasks.push(tokio::spawn(async move {
                run_limited(&limiter, move || {
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    pair.wait();
                    running.fetch_sub(1, Ordering::SeqCst);
                    std::thread::current().id()
                })
                .await
                .unwrap()
            }));
        }
        for task in tasks {
            let thread = timeout(Duration::from_secs(30), task)
                .await
                .expect("jobs never ran in pairs")
                .unwrap();
            assert_ne!(thread, runtime_thread, "the job ran on the runtime");
        }
        assert_eq!(peak.load(Ordering::SeqCst), PERMITS);
    }

    #[tokio::test]
    async fn dropped_callers_do_not_release_permits_while_their_hash_runs() {
        const PERMITS: usize = 2;
        let limiter = Arc::new(Semaphore::new(PERMITS));
        let running = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let (started_tx, mut started_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let release_rx = Arc::new(std::sync::Mutex::new(release_rx));

        // First wave: PERMITS jobs that run until released.
        let mut first = Vec::new();
        for _ in 0..PERMITS {
            let (limiter, running, peak, started, release) = (
                limiter.clone(),
                running.clone(),
                peak.clone(),
                started_tx.clone(),
                release_rx.clone(),
            );
            first.push(tokio::spawn(async move {
                let _ = run_limited(&limiter, move || {
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    let _ = started.send(());
                    let _ = release.lock().unwrap().recv();
                    running.fetch_sub(1, Ordering::SeqCst);
                })
                .await;
            }));
        }
        for _ in 0..PERMITS {
            timeout(Duration::from_secs(30), started_rx.recv())
                .await
                .expect("the first jobs never started");
        }
        // The callers go away while their jobs still run.
        for task in &first {
            task.abort();
        }
        for task in first {
            let _ = task.await;
        }
        assert_eq!(
            limiter.available_permits(),
            0,
            "an aborted caller released its permit"
        );
        // Second wave: must wait, because the permits still belong to the running jobs.
        let mut second = Vec::new();
        for _ in 0..PERMITS {
            let (limiter, running, peak) = (limiter.clone(), running.clone(), peak.clone());
            second.push(tokio::spawn(async move {
                run_limited(&limiter, move || {
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    running.fetch_sub(1, Ordering::SeqCst);
                })
                .await
                .unwrap();
            }));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(
            limiter.available_permits(),
            0,
            "a permit was released early"
        );
        assert_eq!(
            running.load(Ordering::SeqCst),
            PERMITS,
            "a second job started"
        );
        for _ in 0..PERMITS {
            release_tx.send(()).unwrap();
        }
        for task in second {
            timeout(Duration::from_secs(30), task)
                .await
                .unwrap()
                .unwrap();
        }
        assert_eq!(peak.load(Ordering::SeqCst), PERMITS);
    }
}
