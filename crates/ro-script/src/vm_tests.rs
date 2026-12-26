//! The limits hold even in a VM whose scripts could catch errors, which no real script can.

use ro_util::ManualClock;

use super::*;

const FILE: &str = "test.luau";
const BUDGET: RunBudget = RunBudget {
    steps: 1_000,
    backstop: Duration::from_millis(50),
    bytes: 256 * 1024,
};

fn vm(extra: &[&str]) -> Vm {
    let stage = Arc::new(StageCell::default());
    Vm::with_globals(
        16 * 1024 * 1024,
        Arc::new(ManualClock::new(0)),
        &stage,
        extra,
    )
    .unwrap()
}

fn run(vm: &Vm, source: &str) -> (Used, Result<(), Failure>) {
    let bytecode = mlua::chunk::Compiler::new().compile(source).unwrap();
    vm.run(FILE, BUDGET, |vm| vm.execute(FILE, &bytecode))
}

#[test]
fn an_endless_loop_inside_pcall_ends_too() {
    let vm = vm(&["pcall", "xpcall"]);
    for source in [
        "pcall(function() while true do end end)",
        "while true do pcall(function() while true do end end) end",
        "while true do pcall(error) end",
        "local function f() pcall(f) pcall(f) end f()",
        "xpcall(function() while true do end end, function() while true do end end)",
    ] {
        let (used, result) = run(&vm, source);
        let failure = result.unwrap_err();
        assert_eq!(failure.kind, FailureKind::Timeout, "{source}");
        assert_eq!(used.steps, BUDGET.steps, "{source}");
    }
    // Not even the script's last word after a caught stop counts as success, and the VM lives on.
    assert_eq!(run(&vm, "assert(pcall(function() end))").1, Ok(()));
}

#[test]
fn a_caught_memory_error_leaves_a_working_vm() {
    let vm = vm(&["pcall"]);
    let hoard = "local ok = pcall(function() local s = 'x' while true do s = s .. s end end) \
                 assert(not ok)";
    for _ in 0..20 {
        assert_eq!(run(&vm, hoard).1, Ok(()));
    }
    assert_eq!(run(&vm, "assert(1 + 1 == 2)").1, Ok(()));
}

#[test]
fn a_stop_names_the_line() {
    let (_, result) = run(&vm(&[]), "local x = 1\nwhile true do\n  x += 1\nend");
    let failure = result.unwrap_err();
    assert!(matches!(failure.line, Some(2..=4)), "{failure:?}");
}

/// Steps, not time, end a script (R-ARCH-8): the same endless script on a clock that stands still
/// stops at the same step and in the same line, in the same VM and in a fresh one (plan T4 step 2).
#[test]
fn the_same_script_stops_at_the_same_step() {
    let source = "local x = 1\nwhile true do\n  x += 1\nend";
    let first_vm = vm(&[]);
    let (first, first_result) = run(&first_vm, source);
    let first_failure = first_result.unwrap_err();
    assert_eq!(first_failure.kind, FailureKind::Timeout);
    let stop = first.stop.unwrap();
    assert_eq!(stop.reason, StopReason::Steps);
    assert!(stop.line.is_some(), "vacuum guard: the stop names a line");
    assert_eq!(
        first.steps, BUDGET.steps,
        "vacuum guard: the run used its steps"
    );

    let (again, again_result) = run(&first_vm, source);
    assert_eq!(again, first, "the same VM, a second run");
    assert_eq!(again_result.unwrap_err(), first_failure);

    let (fresh, fresh_result) = run(&vm(&[]), source);
    assert_eq!(fresh, first, "a fresh VM");
    assert_eq!(fresh_result.unwrap_err(), first_failure);
}

#[test]
fn garbage_of_many_runs_stays_far_below_the_limit() {
    let vm = vm(&[]);
    let mut most = 0;
    for _ in 0..500 {
        let source = "local t = {} for i = 1, 300 do t[i] = {i, i} end";
        assert_eq!(run(&vm, source).1, Ok(()));
        most = most.max(vm.lua.used_memory());
    }
    assert!(most > 0, "vacuum guard");
    assert!(most < vm.bytes / 2, "{most}");
}

#[test]
fn the_vm_and_its_parts_can_move_between_threads() {
    fn needs_send<T: Send>() {}
    needs_send::<Vm>();
    needs_send::<StageCell>();
}
