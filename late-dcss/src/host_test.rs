use super::*;

#[test]
fn macro_dirs_are_distinct_per_playname() {
    let a = macro_dir("/data", "alice");
    let b = macro_dir("/data", "bob");
    assert_ne!(a, b);
    assert_eq!(a, "/data/.crawl/macros/alice");
    // A trailing slash on the configured data dir must not double up.
    assert_eq!(macro_dir("/data/", "bob"), "/data/.crawl/macros/bob");
}

#[test]
fn crawl_args_never_reforce_macro_dir_or_save_dir_as_extra_opts() {
    // Regression guard for the 2026-08-05 prod outage: `macro_dir`/`save_dir`
    // are DisabledGameOption on this build (SAVE_DIR_PATH is baked in because
    // the Dockerfile's `prefix=/opt/dcss` matches crawl's Makefile `/opt%`
    // rule, which force-sets SAVEDIR), so ANY `-extra-opt-last macro_dir=...`
    // or `save_dir=...` makes crawl reject the whole options line at launch.
    // Per-player macro isolation is `-macro <dir>` alone (SysEnv.macro_dir,
    // consumed outside the option system); see crawl_args' doc comment.
    let args = crawl_args(
        "alice",
        "/data/.crawl/macros/alice",
        "/data/.crawl/morgue/alice",
        Some("/data/rc/alice.rc"),
    );
    assert!(
        args.iter().all(|a| !a.starts_with("macro_dir=")),
        "must never pass macro_dir as an extra-opt; args={args:?}"
    );
    assert!(
        args.iter().all(|a| !a.starts_with("save_dir=")),
        "must never pass save_dir as an extra-opt; args={args:?}"
    );
    let rc = args.iter().position(|a| a == "-rc").expect("-rc present");
    assert_eq!(args[rc + 1], "/data/rc/alice.rc");
    let macro_flag = args
        .iter()
        .position(|a| a == "-macro")
        .expect("-macro present");
    assert_eq!(args[macro_flag + 1], "/data/.crawl/macros/alice");

    // Same story for the morgue: the per-player directory every published
    // link resolves through arrives as `-morgue`, never as an extra-opt.
    assert!(
        args.iter().all(|a| !a.starts_with("morgue_dir=")),
        "morgue isolation is `-morgue <dir>`, not an extra-opt; args={args:?}"
    );
    let morgue_flag = args
        .iter()
        .position(|a| a == "-morgue")
        .expect("-morgue present");
    assert_eq!(args[morgue_flag + 1], "/data/.crawl/morgue/alice");

    // No rc pushed: no -rc pair sneaks in.
    let args = crawl_args(
        "bob",
        "/data/.crawl/macros/bob",
        "/data/.crawl/morgue/bob",
        None,
    );
    assert!(!args.contains(&"-rc".to_string()));
}

#[test]
fn crawl_args_keep_a_pushed_rc_from_opening_the_startup_menu() {
    // crawl's startup menu lists every save in the shared playground behind an
    // editable name field, so whoever reaches it can open another player's
    // game. An rc `name_bypasses_menu = false` line asks for that menu at
    // launch; only an `-extra-opt-last` is applied after the rc.
    for rc in [Some("/data/rc/alice.rc"), None] {
        let args = crawl_args(
            "alice",
            "/data/.crawl/macros/alice",
            "/data/.crawl/morgue/alice",
            rc,
        );
        assert!(
            args.windows(2)
                .any(|pair| pair == ["-extra-opt-last", "name_bypasses_menu=true"]),
            "the menu bypass must be forced after the rc; args={args:?}"
        );
    }
}

#[test]
fn rc_paths_are_distinct_per_playname() {
    assert_eq!(rc_path("/data", "alice"), "/data/rc/alice.rc");
    assert_eq!(rc_path("/data/", "bob"), "/data/rc/bob.rc");
}

fn scratch_data_dir(test: &str) -> String {
    let dir = std::env::temp_dir().join(format!("late-dcss-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.to_str().expect("utf-8 temp dir").to_string()
}

#[test]
fn materialize_writes_then_clears_the_rc_file() {
    let data_dir = scratch_data_dir("materialize");

    let path = materialize_rc(&data_dir, "alice", Some("autopickup = $?!+\n"))
        .expect("push should land a file");
    assert_eq!(
        std::fs::read_to_string(&path).expect("rc readable"),
        "autopickup = $?!+\n"
    );

    // An empty push deletes the file and reports no rc to use.
    assert_eq!(materialize_rc(&data_dir, "alice", Some("")), None);
    assert!(std::fs::metadata(&path).is_err());
    // Clearing again (nothing on disk) stays quiet.
    assert_eq!(materialize_rc(&data_dir, "alice", Some("")), None);
}

#[test]
fn materialize_none_keeps_whatever_is_on_disk() {
    let data_dir = scratch_data_dir("none");

    // No push, no file: launch with defaults.
    assert_eq!(materialize_rc(&data_dir, "bob", None), None);

    // No push, existing file (written by a newer client earlier): keep using it.
    let path = materialize_rc(&data_dir, "bob", Some("show_more = false\n")).expect("file lands");
    assert_eq!(materialize_rc(&data_dir, "bob", None), Some(path));
}
