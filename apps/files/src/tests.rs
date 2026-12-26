// SPDX-License-Identifier: GPL-3.0-or-later
//! What a person does in Files, from start to end. Every file is in a folder of the test's own.
use super::*;
use nk::check::Story;
use std::fs;

/// A home with a few things in it, and nothing of the person's.
fn home() -> Sources {
    let home = tempfile::tempdir().unwrap().keep();
    for folder in ["Documents", "Pictures", ".config"] {
        fs::create_dir(home.join(folder)).unwrap();
    }
    for file in ["letter.txt", "notes.txt", "photo.jpg"] {
        fs::write(home.join(file), file).unwrap();
    }
    fs::write(home.join("Documents/budget.ods"), "1").unwrap();
    Sources {
        config: home.join(".config"),
        data: home.join(".data"),
        cache: home.join(".cache"),
        mountinfo: home.join("none"),
        media: None,
        home,
    }
}
fn app() -> App {
    let mut app = App::new(home(), None).unwrap();
    app.width = 940.;
    wait(&mut app);
    app
}
fn still(app: &App) -> bool {
    app.job.is_none() && app.waiting.is_empty() && !app.folder.busy()
}
fn wait(app: &mut App) {
    while !still(app) {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
fn with(change: impl FnOnce(&mut App)) -> App {
    let mut app = app();
    change(&mut app);
    wait(&mut app);
    app
}
fn pick(name: &'static str) -> impl FnOnce(&mut App) {
    move |app| {
        let i = app.folder.rows.iter().position(|e| e.name == name).unwrap();
        app.folder.pick(i, i, [i].into());
    }
}

nk::check_app!(window(), {
    "icons" => app(),
    "list" => with(|app| app.view = View::List),
    "gallery" => with(|app| app.view = View::Gallery),
    "picked" => with(pick("notes.txt")),
    "writing the path" => with(|app| app.written = Some("/home".into())),
    "nothing found" => with(|app| app.folder.search("zzz".into())),
    "empty" => with(|app| app.folder.go(app.sources.home.join("Pictures"))),
    "gone" => with(|app| app.folder.go("/nowhere/at/all".into())),
    "trash" => with(|app| {
        let from = vec![app.sources.home.join("notes.txt")];
        app.work(Task::Trash { from, data: app.sources.data.clone() });
        wait(app);
        app.folder.go(trash_files(&app.sources));
    }),
    "naming" => with(|app| app.naming = Some((Naming::Folder, "Documents".into(), Some("taken")))),
    "said" => with(|app| app.say(t("no_permission").into(), vec![])),
});

#[test]
fn copying_a_file_into_another_folder() {
    let story = Story::new("copying", window(), app())
        .change(pick("letter.txt"))
        .key("<Control>c")
        .change(|app| app.folder.go(app.sources.home.join("Documents")))
        .until(still)
        .key("<Control>v")
        .until(still)
        .key("<Control>v")
        .until(still)
        .sees("letter (2).txt");
    let documents = story.model().sources.home.join("Documents");
    assert_eq!(
        fs::read_to_string(documents.join("letter (2).txt")).unwrap(),
        "letter.txt"
    );
    assert!(story.model().sources.home.join("letter.txt").exists());
}

#[test]
fn throwing_a_file_away_and_thinking_again() {
    let story = Story::new("trash", window(), app())
        .change(pick("letter.txt"))
        .key("Delete")
        .until(still)
        .sees_no("letter.txt")
        .key("Tab")
        .click("told/button")
        .until(still)
        .sees("letter.txt");
    assert!(story.model().sources.home.join("letter.txt").exists());
}

#[test]
fn a_new_folder_and_its_name_changed() {
    let story = Story::new("naming", window(), app())
        .key("<Control><Shift>n")
        .write("name", "Documents")
        .sees("There is already something with that name here.")
        .write("name", "Letters")
        .answer("ok")
        .until(still)
        .sees("Letters")
        .key("F2")
        .write("name", "Post")
        .answer("ok")
        .until(still)
        .sees("Post")
        .sees_no("Letters");
    assert!(story.model().sources.home.join("Post").is_dir());
}

#[test]
fn moving_with_cut_and_going_back() {
    let story = Story::new("moving", window(), app())
        .change(pick("notes.txt"))
        .key("<Control>x")
        .change(|app| app.folder.go(app.sources.home.join("Pictures")))
        .until(still)
        .key("<Control>v")
        .until(still)
        .sees("notes.txt")
        .change(|app| app.folder.step(true))
        .until(still)
        .sees("letter.txt")
        .sees_no("notes.txt");
    assert!(
        story
            .model()
            .sources
            .home
            .join("Pictures/notes.txt")
            .exists()
    );
}

#[test]
fn hidden_files_are_shown_when_asked() {
    Story::new("hidden", window(), app())
        .sees_no(".config")
        .key("<Control>h")
        .until(still)
        .sees(".config")
        .key("<Control>f")
        .write("search", "phot")
        .sees("photo.jpg")
        .sees_no("notes.txt");
}

#[test]
fn escape_leaves_the_search_and_what_is_picked_and_never_the_window() {
    Story::new("escape", window(), app())
        .change(pick("letter.txt"))
        .sees("1 selected")
        .key("Escape")
        .sees_no("selected")
        .key("Escape")
        .sees("letter.txt");
}

#[test]
fn going_to_a_written_path_and_up_by_its_folders() {
    Story::new("path", window(), app())
        .change(|app| app.folder.go(app.sources.home.join("Documents")))
        .until(still)
        .sees("budget.ods")
        .key("<Control>l")
        .write("path/input", "~/Pictures")
        .key("Return")
        .until(still)
        .sees_no("budget.ods")
        .key("<Control>l")
        .write("path/input", "/nowhere/at/all")
        .key("Return")
        .sees("There is nothing at that path.")
        .key("Escape")
        .click(format!("path/part/{}", home_depth()))
        .until(still)
        .sees("letter.txt");
}
/// Where the test's home folder is among the folders of its path.
fn home_depth() -> usize {
    std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .components()
        .count()
}

#[test]
fn a_trash_never_used_is_empty_and_not_in_trouble() {
    let mut app = app();
    app.folder.go(trash_files(&app.sources));
    assert!(!app.folder.path.exists());
    Story::new("empty trash", window(), app)
        .until(still)
        .sees(t("empty_trash"))
        .sees_no(t("cannot_read"));
}
