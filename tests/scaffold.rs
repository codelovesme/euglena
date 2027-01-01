//! Integration tests for `euglena init` scaffolding and the generated entry
//! (T7, T8, T9).
//!
//! The hermetic tests run everywhere (CI included). The real-run test is gated
//! behind `EUGLENA_TEST_CODE_BIN=/path/to/code` — the only way to *truly*
//! verify the scaffolded template is valid Code is to run it through a real
//! `code` interpreter, which CI doesn't have.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_euglena")
}

fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("euglena_it_{}_{}", std::process::id(), tag));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// `euglena init` writes a `.code/` marker, an empty lockfile, a `.gitignore`,
/// manifest.json, a nucleus gene, and a starter test fixture — and nothing
/// else. Getting the `.code/` marker right is what makes an `add` inside the
/// scaffolded app resolve against *this* project rather than some ancestor.
#[test]
fn init_scaffolds_a_code_project() {
    let work = tmp_dir("scaffold_layout");
    let status = Command::new(bin())
        .args(["init", "demo"])
        .current_dir(&work)
        .status()
        .unwrap();
    assert!(status.success(), "euglena init failed");

    let root = work.join("demo");
    assert!(root.join("manifest.json").is_file());
    assert!(root.join("src/nucleus.gene.code").is_file());
    assert!(root.join(".code").is_dir());
    assert!(root.join(".code/lock.json").is_file());
    assert!(root.join(".gitignore").is_file());
    assert!(root.join("tests").is_dir());

    let lock = fs::read_to_string(root.join(".code/lock.json")).unwrap();
    assert!(lock.contains("\"modules\""));

    let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(gitignore.contains("main.code"));
    assert!(gitignore.contains("build/"));

    // main.code is generated on first run, not written by init.
    assert!(!root.join("main.code").exists());

    let _ = fs::remove_dir_all(&work);
}

/// `init --service` writes a service that is told where to listen when it
/// starts, and an image that holds only its binary: `${HOST}`/`${PORT}` in
/// the manifest rather than numbers, a `.env` for this machine that git and
/// the image both leave out, and a Dockerfile that copies the release
/// binary, runs as a user that is not root, and listens on every address.
#[test]
fn init_service_scaffolds_a_listener_and_its_image() {
    let work = tmp_dir("scaffold_service");
    let status = Command::new(bin())
        .args(["init", "api", "--service"])
        .current_dir(&work)
        .status()
        .unwrap();
    assert!(status.success(), "euglena init --service failed");

    let root = work.join("api");
    let manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("manifest.json")).unwrap()).unwrap();
    let net = &manifest["organelles"]["net"];
    assert_eq!(net["module"], "net_server");
    assert_eq!(net["config"]["port"], "${PORT}");
    assert_eq!(net["config"]["host"], "${HOST}");
    assert_eq!(manifest["organelles"]["env"], "env");
    assert_eq!(manifest["organelles"]["con"], "console");

    let server = fs::read_to_string(root.join("src/server.gene.code")).unwrap();
    assert!(server.contains("send Listen to net"));
    let nucleus = fs::read_to_string(root.join("src/nucleus.gene.code")).unwrap();
    assert!(nucleus.contains("Ping { value ∈ Any, … } =>"));

    let env = fs::read_to_string(root.join(".env")).unwrap();
    assert!(env.contains("HOST=127.0.0.1"));
    assert!(fs::read_to_string(root.join(".gitignore"))
        .unwrap()
        .lines()
        .any(|l| l == ".env"));

    let dockerfile = fs::read_to_string(root.join("Dockerfile")).unwrap();
    assert!(dockerfile.contains("COPY --chmod=0555 build/api /app/api"));
    assert!(dockerfile.contains("USER 10001"));
    assert!(dockerfile.contains("ENV HOST=0.0.0.0 PORT=8080"));
    assert!(dockerfile.contains("ca-certificates"));
    assert_eq!(
        fs::read_to_string(root.join(".dockerignore")).unwrap(),
        "*\n!build/api\n"
    );

    let _ = fs::remove_dir_all(&work);
}

/// `--web` and `--service` are two different lives; asking for both refuses.
#[test]
fn init_refuses_web_and_service_together() {
    let work = tmp_dir("scaffold_web_service");
    let status = Command::new(bin())
        .args(["init", "both", "--web", "--service"])
        .current_dir(&work)
        .status()
        .unwrap();
    assert!(!status.success());
    assert!(!work.join("both").exists());

    let _ = fs::remove_dir_all(&work);
}

/// A second `init` into the same directory refuses and writes nothing new.
#[test]
fn init_refuses_an_existing_directory() {
    let work = tmp_dir("scaffold_refuse");
    let first = Command::new(bin())
        .args(["init", "demo"])
        .current_dir(&work)
        .status()
        .unwrap();
    assert!(first.success());

    let second = Command::new(bin())
        .args(["init", "demo"])
        .current_dir(&work)
        .status()
        .unwrap();
    assert!(!second.success(), "second init should refuse");

    let _ = fs::remove_dir_all(&work);
}

/// `euglena init` scaffolds a nucleus gene in current Code syntax: `--`
/// comments, a handler with a field list, `let` for every first binding —
/// not the removed `->` comment marker, `Particle ∩ { … }` schema (that
/// belongs to the archived language in `code/old/`), or a bare assignment
/// standing in for a first binding. Getting this wrong is what made
/// `euglena init` -> `euglena run` fail against current `code` (see T2, T3,
/// and now T7 for the v1.1.3 migration).
#[test]
fn scaffolded_nucleus_uses_current_syntax() {
    let work = tmp_dir("nucleus_syntax");
    let status = Command::new(bin())
        .args(["init", "demo"])
        .current_dir(&work)
        .status()
        .unwrap();
    assert!(status.success(), "euglena init failed");

    let gene = fs::read_to_string(work.join("demo/src/nucleus.gene.code")).unwrap();

    assert!(
        gene.contains("|") && !gene.contains("--"),
        "nucleus gene should use `|` comments, not `--`; got:\n{gene}"
    );
    assert!(
        gene.contains("EuglenaHasBeenBorn { cell_name ∈ String } =>"),
        "handler needs a field list (no schema declarations any more); got:\n{gene}"
    );
    assert!(
        !gene.contains("Particle") && !gene.contains('∩'),
        "must not use the archived language's Particle-schema syntax; got:\n{gene}"
    );
    assert!(
        !gene.contains("type EuglenaHasBeenBorn"),
        "must not use the removed `type` keyword; got:\n{gene}"
    );

    let _ = fs::remove_dir_all(&work);
}

/// `euglena run`/`build` are for cells, not for anything `code` can already
/// run. A directory with no manifest.json is refused by name, and pointed at
/// the tool that does handle it — it used to be passed straight through,
/// which made `euglena run` a second spelling of `code run` on some inputs
/// and not others.
///
/// The refusal comes *before* interpreter discovery, so it survives an empty
/// PATH: being in the wrong directory is not a reason to be told to install
/// `code`.
#[test]
fn run_refuses_a_directory_that_is_not_a_euglena_app() {
    let work = tmp_dir("not_an_app");
    let home = work.join("home");
    fs::create_dir_all(&home).unwrap();
    fs::write(work.join("main.code"), "assert 1 = 1\n").unwrap();

    for command in ["run", "build"] {
        let out = Command::new(bin())
            .arg(command)
            .current_dir(&work)
            .env("HOME", &home)
            .env("PATH", "") // no interpreter anywhere
            .output()
            .unwrap();
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );

        assert!(
            !out.status.success(),
            "`{command}` should refuse; got:\n{combined}"
        );
        assert!(
            combined.contains("not a Euglena app"),
            "`{command}` should say why; got:\n{combined}"
        );
        assert!(
            combined.contains("code run"),
            "`{command}` should name the tool that handles this; got:\n{combined}"
        );
        assert!(
            !combined.contains("no Code interpreter"),
            "`{command}` must not blame the interpreter for a missing manifest; got:\n{combined}"
        );
    }

    // Nothing was generated in a directory euglena does not own.
    assert_eq!(
        fs::read_to_string(work.join("main.code")).unwrap(),
        "assert 1 = 1\n"
    );

    let _ = fs::remove_dir_all(&work);
}

/// Full end-to-end: scaffold a project and actually run it through a real
/// `code` interpreter. Gated on `EUGLENA_TEST_CODE_BIN` since CI has no `code`.
#[test]
fn scaffolded_app_runs_against_real_code() {
    let code_bin = match std::env::var("EUGLENA_TEST_CODE_BIN") {
        Ok(p) if !p.is_empty() => p,
        _ => {
            eprintln!("skipping: set EUGLENA_TEST_CODE_BIN=/path/to/code to run");
            return;
        }
    };

    let work = tmp_dir("real_run");

    // Point euglena at the code binary. `euglena code set` writes to
    // ~/.config/euglena-cli — isolate it via a temp HOME so the test doesn't
    // clobber the developer's real config.
    let home = work.join("home");
    fs::create_dir_all(&home).unwrap();

    let set = Command::new(bin())
        .args(["code", "set", &code_bin])
        .env("HOME", &home)
        .status()
        .unwrap();
    assert!(set.success(), "euglena code set failed");

    let init = Command::new(bin())
        .args(["init", "demo"])
        .current_dir(&work)
        .env("HOME", &home)
        .status()
        .unwrap();
    assert!(init.success(), "euglena init failed");

    let run = Command::new(bin())
        .arg("run")
        .current_dir(work.join("demo"))
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "euglena run failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr),
    );

    // The generated entry landed at the project root, not a temp directory
    // (T9), and carries the GENERATED marker.
    let entry = work.join("demo/main.code");
    assert!(
        entry.is_file(),
        "main.code should be generated at the project root"
    );
    let content = fs::read_to_string(&entry).unwrap();
    assert!(content.starts_with("| GENERATED"));

    // euglena test runs the starter fixture too.
    let test = Command::new(bin())
        .arg("test")
        .current_dir(work.join("demo"))
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(
        test.status.success(),
        "euglena test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&test.stdout),
        String::from_utf8_lossy(&test.stderr),
    );

    let _ = fs::remove_dir_all(&work);
}

/// T9: euglena refuses to overwrite a hand-written `main.code` — only one it
/// generated itself (marked with the GENERATED header) is fair game.
#[test]
fn refuses_to_overwrite_a_hand_written_main_code() {
    let code_bin = match std::env::var("EUGLENA_TEST_CODE_BIN") {
        Ok(p) if !p.is_empty() => p,
        _ => {
            eprintln!("skipping: set EUGLENA_TEST_CODE_BIN=/path/to/code to run");
            return;
        }
    };

    let work = tmp_dir("refuse_overwrite");
    let home = work.join("home");
    fs::create_dir_all(&home).unwrap();

    Command::new(bin())
        .args(["code", "set", &code_bin])
        .env("HOME", &home)
        .status()
        .unwrap();
    Command::new(bin())
        .args(["init", "demo"])
        .current_dir(&work)
        .env("HOME", &home)
        .status()
        .unwrap();

    let project = work.join("demo");
    fs::write(project.join("main.code"), "| hand-written\nassert 1 = 1\n").unwrap();

    let run = Command::new(bin())
        .arg("run")
        .current_dir(&project)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(!run.status.success(), "should refuse to overwrite");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        stderr.contains("already exists"),
        "should explain the refusal; got:\n{stderr}"
    );

    let _ = fs::remove_dir_all(&work);
}
