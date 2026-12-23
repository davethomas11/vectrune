use std::{fs, path::Path, process::Command};

fn run(dir: &Path, source: &str, success: bool) -> String {
    let script = dir.join("example.vect");
    fs::write(&script, format!("#!VECT\n{source}\n")).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_vectrune"))
        .arg(script)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&result.stderr);
    assert_eq!(result.status.success(), success, "{err}");
    if success {
        String::from_utf8(result.stdout).unwrap()
    } else {
        err.into_owned()
    }
}

#[test]
fn documents_and_native_io() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    run(
        root,
        r##"file.mkdir("data/nested")
file.write("data/z", "ok")
file.write("data/a", "title: Test")
names = file.list("data")
doc = yaml.parse(file.read("data/" + names[0]))
time = date.parse("2026-01-01T00:30:00+01:00")
css = rune.css("#!RUNE\n@Style/demo\nrules:\n    body:\n        color = red", "demo")
html = markdown.render("**ok** <script>x</script> [link](javascript:alert)")
file.write("result", doc.title + time.rss + css + html)"##,
        true,
    );
    let result = fs::read_to_string(root.join("result")).unwrap();
    assert!(result.contains("TestWed, 31 Dec 2025 23:30:00 GMT"));
    assert!(result.contains("color: red") && result.contains("<strong>ok</strong>"));
    assert!(!result.contains("<script>") && !result.contains("javascript:"));
    assert!(run(root, "fail(\"bad input\")", false).contains("bad input"));
    assert!(run(root, "d = date.parse(\"bad\")", false).contains("date.parse"));
}

#[test]
fn publish_replaces_only_managed_output() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    run(
        root,
        r#"file.publish("out", [{path:"a/b",text:"first"}])"#,
        true,
    );
    for bad in ["../escape", "/outside", ".vectrune-output", "x/../y"] {
        run(
            root,
            &format!(r#"file.publish("out", [{{path:"{bad}",text:"bad"}}])"#),
            false,
        );
        assert_eq!(fs::read_to_string(root.join("out/a/b")).unwrap(), "first");
    }
    run(
        root,
        r#"file.publish("out", [{path:"c",text:"next"}])"#,
        true,
    );
    assert!(!root.join("out/a").exists());
    fs::create_dir(root.join("user")).unwrap();
    run(root, r#"file.publish("user", [])"#, false);
    run(root, r#"file.publish("..", [])"#, false);
}
