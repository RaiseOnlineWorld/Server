use ro_server::env::load_dotenv_from;

#[test]
fn missing_file_is_fine() {
    let tmp = tempfile::tempdir().unwrap();
    load_dotenv_from(tmp.path()).unwrap();
}

#[test]
fn value_from_file_becomes_visible_and_parent_dirs_are_searched() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(
        tmp.path().join(".env"),
        "RO_TEST_DOTENV_VISIBLE=from-file\n",
    )
    .unwrap();
    let child = tmp.path().join("a").join("b");
    std::fs::create_dir_all(&child).unwrap();
    load_dotenv_from(&child).unwrap();
    assert_eq!(
        std::env::var("RO_TEST_DOTENV_VISIBLE").as_deref(),
        Ok("from-file")
    );
}

#[test]
fn real_environment_wins_over_file() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join(".env"), "RO_TEST_DOTENV_WINS=from-file\n").unwrap();
    temp_env::with_var("RO_TEST_DOTENV_WINS", Some("from-env"), || {
        load_dotenv_from(tmp.path()).unwrap();
        assert_eq!(
            std::env::var("RO_TEST_DOTENV_WINS").as_deref(),
            Ok("from-env")
        );
    });
}

#[test]
fn malformed_file_is_an_error_that_does_not_echo_its_content() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(
        tmp.path().join(".env"),
        "RO_DB_URL=\"unterminated hunter2pw\n",
    )
    .unwrap();
    let err = load_dotenv_from(tmp.path()).unwrap_err();
    let shown = format!("{err:#} {err:?}");
    assert!(!shown.contains("hunter2pw"), "secret echoed: {shown}");
    assert!(
        shown.contains(".env"),
        "error should name the file: {shown}"
    );
}
