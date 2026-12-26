//! The page of the Export Character Scroll (K245 (1)): the code is shown once and logged never, a password guards the
//! gift, and wrong codes make an account wait.

use super::*;
use ro_db::character_export::ExportRefusal;

const HERO: CharacterId = CharacterId(7);
const CODE: &str = "ABCDE-FGH12-ABCDE-FGH12";

fn hero(name: &str) -> OwnCharacter {
    OwnCharacter {
        character: HERO,
        name: name.to_owned(),
        level: 61,
        free_from: None,
    }
}

#[tokio::test]
async fn a_character_is_given_with_the_password_and_the_code_is_shown_once() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    f.gateway.transfers.lock().unwrap().0 = vec![hero("Alp")];
    let path = "/panel/transfer/give";
    let page = f.get(&ali, "/panel/transfer").await.body;
    assert!(page.contains("Alp") && page.contains("Export Character Scroll"));

    let page = f
        .submit(&ali, path, &[("character", "7"), ("present", PASSWORD)])
        .await;
    assert!(page.body.contains("Tick the box"));
    let wrong = [("character", "7"), ("present", "wrong-one"), ("sure", "1")];
    let page = f.submit(&ali, path, &wrong).await;
    assert!(page.body.contains("password is wrong"), "{}", page.body);
    assert_eq!(f.gateway.changes(), []);

    let right = [("character", "7"), ("present", PASSWORD), ("sure", "1")];
    // The answer itself shows the code: there is no page to come back to.
    let csrf = f.csrf(&ali).await;
    let mut fields = vec![("csrf", csrf.as_str())];
    fields.extend(right);
    let page = f.post(&ali, path, &fields).await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(f.gateway.changes(), [Asked::GiveCharacter(f.ali.id, HERO)]);
    let shown = f.gateway.given.lock().unwrap().clone().unwrap().shown();
    assert!(page.body.contains(&shown));
    let again = f.get(&ali, "/panel/transfer").await.body;
    assert!(!again.contains(&shown), "only once");
}

#[tokio::test]
async fn a_refused_gift_shows_the_reason_and_no_code() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    *f.gateway.answer.lock().unwrap() = Err(PanelFailure::Transfer(ExportRefusal::InAClan));
    let fields = [("character", "7"), ("present", PASSWORD), ("sure", "1")];
    let page = f.submit(&ali, "/panel/transfer/give", &fields).await;
    assert!(page.body.contains("is in a clan"), "{}", page.body);
    let code = f.gateway.given.lock().unwrap().clone().unwrap().shown();
    assert!(!page.body.contains(&code));
}

#[tokio::test]
async fn a_character_on_its_way_is_named_safely_and_taken_back() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    *f.gateway.transfers.lock().unwrap() = (
        vec![hero(HOSTILE)],
        vec![OpenExport {
            character: hero(HOSTILE),
            expires_at: in_hours(3),
        }],
    );
    let page = f.get(&ali, "/panel/transfer").await.body;
    assert_eq!(page.matches(ESCAPED).count(), 2);
    assert!(!page.contains("<script"));
    let page = f
        .submit(&ali, "/panel/transfer/take-back", &[("character", "7")])
        .await;
    assert!(page.body.contains("yours again"));
    assert_eq!(f.gateway.changes(), [Asked::TakeBack(f.ali.id, HERO)]);
}

/// Five wrong ones, mistyped or unknown, and the sixth is not even looked at for an hour, not the right one either.
#[tokio::test]
async fn wrong_codes_make_the_account_wait() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let path = "/panel/transfer/take";
    *f.gateway.answer.lock().unwrap() = Err(PanelFailure::Transfer(ExportRefusal::NoSuchCode));
    for typed in ["no code", CODE, CODE, CODE, CODE] {
        let page = f.submit(&ali, path, &[("code", typed)]).await;
        assert!(page.body.contains("This code is not valid"), "{typed}");
    }
    assert_eq!(
        f.gateway.changes().len(),
        4,
        "a mistyped one is not looked for"
    );
    *f.gateway.answer.lock().unwrap() = Ok(());
    let page = f.submit(&ali, path, &[("code", CODE)]).await;
    assert!(page.body.contains("Too many wrong codes"));
    assert_eq!(f.gateway.changes().len(), 4);
}

#[tokio::test]
async fn a_right_code_brings_the_character_and_another_refusal_is_no_wrong_code() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let path = "/panel/transfer/take";
    *f.gateway.answer.lock().unwrap() = Err(PanelFailure::Transfer(ExportRefusal::NoFreePlace));
    for _ in 0..6 {
        let page = f.submit(&ali, path, &[("code", CODE)]).await;
        assert!(page.body.contains("no free place"));
    }
    *f.gateway.answer.lock().unwrap() = Ok(());
    let page = f
        .submit(&ali, path, &[("code", " abcde fgh12 abcde fgh12 ")])
        .await;
    assert!(page.body.contains("on your account now"));
    let code = ExportCode::read(CODE).unwrap();
    assert_eq!(
        f.gateway.changes().last(),
        Some(&Asked::TakeCharacter(f.ali.id, code))
    );
}

/// K251: a character that waits cannot be chosen, and the page says from when on it can; so does the refusal.
#[tokio::test]
async fn a_character_that_waits_shows_from_when_on() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let waiting = OwnCharacter {
        free_from: Some(in_hours(24)),
        ..hero("Alp")
    };
    f.gateway.transfers.lock().unwrap().0 = vec![waiting.clone()];
    let page = f.get(&ali, "/panel/transfer").await.body;
    // START_MILLIS is 15.01.2027 in Turkish time.
    let day = "16.01.2027";
    assert!(
        page.contains("can be transferred again from") && page.contains(day),
        "{page}"
    );
    assert!(!page.contains("/panel/transfer/give"), "nothing to give");
    f.gateway.transfers.lock().unwrap().0 = vec![waiting, hero("Kaan")];
    let page = f.get(&ali, "/panel/transfer").await.body;
    assert!(page.contains(r#"value="7" disabled"#) && page.contains(r#"value="7" required"#));

    *f.gateway.answer.lock().unwrap() =
        Err(PanelFailure::Transfer(ExportRefusal::TooSoon(in_hours(24))));
    let fields = [("character", "7"), ("present", PASSWORD), ("sure", "1")];
    let page = f.submit(&ali, "/panel/transfer/give", &fields).await;
    assert!(page.body.contains("transferred lately") && page.body.contains(day));
}

/// Everything this thread logs while it is installed.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The code is on one page only, which no browser keeps, in no address and in no log line, not a wrong one either.
#[tokio::test]
async fn a_code_is_in_no_log_no_address_and_no_kept_page() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let log = Captured::default();
    let writer = log.clone();
    let guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || writer.clone())
            .finish(),
    );
    let csrf = f.csrf(&ali).await;
    let give = [
        ("csrf", csrf.as_str()),
        ("character", "7"),
        ("present", PASSWORD),
        ("sure", "1"),
    ];
    let shown = f.post(&ali, "/panel/transfer/give", &give).await;
    let code = f.gateway.given.lock().unwrap().clone().unwrap().shown();
    assert!(shown.body.contains(&code));
    assert_eq!(shown.headers["cache-control"], "no-store");
    assert_eq!(shown.location(), "");
    let path = "/panel/transfer/take";
    let taken = f
        .post(
            &ali,
            path,
            &[("csrf", csrf.as_str()), ("code", code.as_str())],
        )
        .await;
    assert_eq!(taken.location(), "/panel/transfer");
    *f.gateway.answer.lock().unwrap() = Err(PanelFailure::Transfer(ExportRefusal::NoSuchCode));
    f.post(&ali, path, &[("csrf", csrf.as_str()), ("code", CODE)])
        .await;
    drop(guard);
    let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    // Vacuum guard: all three left a line.
    for line in [
        "given away under a code",
        "came to the account",
        "wrong transfer code",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
    for secret in [code.as_str(), CODE] {
        assert!(!text.contains(secret) && !text.contains(&secret.replace('-', "")));
    }
    let history = f.get(&ali, "/panel/history").await.body;
    assert!(!history.contains(&code));
}
