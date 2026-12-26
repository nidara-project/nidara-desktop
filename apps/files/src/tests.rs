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
    app.job.is_none() && app.waiting.is_empty() && app.errands.is_empty() && !app.folder.busy()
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

fn about(app: &mut App) {
    let picked = app.picked();
    let paths = if picked.is_empty() {
        vec![app.folder.path.clone()]
    } else {
        picked
    };
    let mut about = About::new(paths.clone(), &["text/plain".into()], &app.mime);
    about.size = Some(about::add_up(&paths, &about.stop));
    app.about = Some(about);
}
fn choosing(all: bool) -> Choosing {
    Choosing {
        paths: vec!["/a/letter.txt".into()],
        apps: vec![
            Opener::sample("Editor", true),
            Opener::sample("Writer", true),
            Opener::sample("Player", false),
        ],
        all,
    }
}

/// One of the computer, one plugged in and one plugged in that is not mounted.
fn drives(app: &App) -> Vec<Drive> {
    let stick = app.sources.home.join("Pictures/Stick");
    fs::create_dir_all(&stick).unwrap();
    let drive = |name: &str, path, removable| Drive {
        id: format!("/{name}"),
        name: name.into(),
        path,
        removable,
    };
    vec![
        drive("Data", Some("/mnt/Data".into()), false),
        drive("New", None, true),
        drive("Stick", Some(stick), true),
    ]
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
    "emptying" => with(|app| {
        let from = vec![app.sources.home.join("notes.txt")];
        app.work(Task::Trash { from, data: app.sources.data.clone() });
        wait(app);
        app.folder.go(trash_files(&app.sources));
        app.erasing = Some(None);
    }),
    "naming" => with(|app| app.naming = Some((Naming::Folder, "Documents".into(), Some("taken")))),
    "about a file" => with(|app| {
        pick("letter.txt")(app);
        about(app);
    }),
    "about a folder" => with(about),
    "opening with" => with(|app| app.choosing = Some(choosing(false))),
    "opening with any" => with(|app| app.choosing = Some(choosing(true))),
    "drives" => with(|app| {
        let (send, news) = channel();
        send.send(drives(app)).unwrap();
        app.news = Some(news);
    }),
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

#[test]
fn the_secondary_buttons_menu_is_about_the_files_or_the_folder() {
    let words = |app: &App, on: Key| -> Vec<String> {
        (app.context_menu(&on).into_iter())
            .map(|i| i.label)
            .filter(|l| !l.is_empty())
            .collect()
    };
    let mut one = app();
    assert_eq!(
        words(&one, "".into()),
        ["New folder", "Paste", "Show hidden files", "Properties"]
    );
    assert!(words(&one, "path/edit".into()).is_empty());
    pick("letter.txt")(&mut one);
    assert_eq!(
        words(&one, one.list_key()),
        [
            "Open",
            "Open with…",
            "Cut",
            "Copy",
            "Rename",
            "Move to Trash",
            "Properties"
        ]
    );
    pick("Documents")(&mut one);
    assert!(!words(&one, one.list_key()).contains(&"Open with…".into()));
    one.folder.go(trash_files(&one.sources));
    assert_eq!(words(&one, "".into()), ["Properties"]);
}

#[test]
fn renaming_and_throwing_away_from_the_secondary_buttons_menu() {
    let story = Story::new("menu", window(), app())
        .change(pick("letter.txt"))
        .choose_in_menu("", "Rename")
        .write("name", "post.txt")
        .answer("ok")
        .until(still)
        .sees("post.txt")
        .choose_in_menu("", "Move to Trash")
        .until(still)
        .sees_no("post.txt")
        .choose_in_menu("", "New folder")
        .answer("cancel");
    assert!(!story.model().sources.home.join("post.txt").exists());
}

#[test]
fn what_a_folder_takes_is_said_once_it_is_added_up() {
    Story::new("about", window(), app())
        .change(pick("Documents"))
        .key("<Alt>Return")
        .sees("Folder")
        .until(still)
        .sees("1 B in 1 file")
        .picture("about")
        .answer("close")
        .sees_no("1 B in 1 file");
}

#[test]
fn other_apps_are_shown_when_asked() {
    Story::new("open with", window(), app())
        .change(|app| app.choosing = Some(choosing(false)))
        .sees("Editor")
        .sees_no("Player")
        .picture("open-with")
        .click("all")
        .sees("Player")
        .answer("cancel")
        .sees_no("Editor");
}

#[test]
fn the_gallery_has_one_picked_for_what_is_done_to_it() {
    let mut app = app();
    app.view = View::Gallery;
    app.keep_one_picked();
    assert_eq!(app.picked(), [app.folder.rows[0].path.clone()]);
}

/// The row of `name`, in the person's folder.
fn row(app: &App, name: &str) -> String {
    let path = app.sources.home.join(name);
    let digits = path.as_os_str().as_encoded_bytes().iter();
    let key: String = digits.map(|b| format!("{b:02x}")).collect();
    format!("{}/item/{key}", app.list_key().0)
}
/// The entry of the sidebar for `path`.
fn place(app: &App, path: &Path) -> String {
    let at = app.places.iter().position(|p| p.path() == Some(path));
    format!("places/place/{}", at.expect("a place"))
}

#[test]
fn dragging_a_file_into_a_folder_moves_it_and_can_be_undone() {
    let app = app();
    let (letter, documents) = (row(&app, "letter.txt"), row(&app, "Documents"));
    let story = Story::new("drag", window(), app)
        .drag(letter.as_str(), documents.as_str(), false)
        .until(still)
        .sees_no("letter.txt");
    let home = story.model().sources.home.clone();
    assert!(home.join("Documents/letter.txt").exists());
    let story = story.key("Tab").click("told/button").until(still);
    assert!(home.join("letter.txt").exists());
    assert!(!home.join("Documents/letter.txt").exists());
    // Held down, Control leaves it where it is too.
    let _ = story
        .drag(letter.as_str(), documents.as_str(), true)
        .until(still)
        .sees("letter.txt");
    assert!(home.join("Documents/letter.txt").exists());
}

#[test]
fn several_chosen_are_dragged_together_and_to_the_trash() {
    let app = with(|app| {
        let home = app.sources.home.clone();
        let both = [home.join("letter.txt"), home.join("notes.txt")];
        app.folder.pick_paths(both);
    });
    let trash = place(&app, &trash_files(&app.sources));
    let letter = row(&app, "letter.txt");
    let story = Story::new("drag several", window(), app)
        .drag(letter.as_str(), trash.as_str(), false)
        .until(still)
        .sees_no("letter.txt")
        .sees_no("notes.txt");
    assert_eq!(story.model().said.as_ref().map(|s| s.2.len()), Some(2));
}

#[test]
fn what_is_dragged_never_goes_where_it_is_nor_into_itself() {
    let app = app();
    let at = |name: &str| {
        let i = app.folder.rows.iter().position(|e| e.name == name);
        Activated {
            key: app.list_key(),
            action: String::new(),
            value: i.map(Value::Index),
        }
    };
    let home = app.sources.home.clone();
    let list = nk::files::uri_list([home.join("Documents").as_path()]);
    let carried = nk::drag::Carried::new("").offer(nk::files::URI_LIST, list);
    let landing = |on: Activated, copy| app.take(&on, &nk::drag::Over::of(&carried, copy));
    assert_eq!(landing(at("Documents"), false), None);
    assert_eq!(landing(at("Documents"), true), None);
    // On a file it is on the folder shown, where it already is; a copy of it can be made.
    assert_eq!(landing(at("letter.txt"), false), None);
    assert!(landing(at("letter.txt"), true).is_some());
    // Up by the path, and to the Trash only what is ours.
    let up = Activated {
        key: "".into(),
        action: Do::Breadcrumb.into(),
        value: Some(Value::Index(0)),
    };
    assert_eq!(
        landing(
            Activated {
                key: "crumb".into(),
                ..up
            },
            false
        )
        .map(|t| t.mime)
        .as_deref(),
        Some(nk::files::URI_LIST)
    );
    // From another app it is only copied.
    let there = landing(at("Pictures"), false).unwrap();
    assert_eq!(there.action, nk::drag::DropAction::Copy);
}

#[test]
fn emptying_the_trash_asks_first_and_takes_what_is_hidden_too() {
    let app = with(|app| {
        let home = app.sources.home.clone();
        let from = ["letter.txt", "notes.txt", ".config"].map(|n| home.join(n));
        let data = app.sources.data.clone();
        app.work(Task::Trash {
            from: from.into(),
            data,
        });
        wait(app);
        app.said = None;
        app.folder.go(trash_files(&app.sources));
    });
    let files = app.folder.path.clone();
    let left = move || fs::read_dir(&files).unwrap().count();
    let story = Story::new("emptying", window(), app)
        .sees(".config")
        .choose_in_menu("", "Empty Trash")
        .answer("cancel")
        .until(still);
    assert_eq!(left(), 3);
    let story = story
        .change(pick("letter.txt"))
        .key("Delete")
        .answer("erase")
        .until(still)
        .sees("1 item deleted")
        .sees_no("letter.txt");
    assert_eq!(left(), 2);
    let _ = story
        .change(|app| app.folder.clear_picked())
        .click("empty-trash")
        .answer("erase")
        .until(still)
        .sees("The Trash is empty");
    assert_eq!(left(), 0);
}

#[test]
fn a_name_is_changed_without_its_extension() {
    let story = Story::new("extension", window(), app())
        .change(pick("letter.txt"))
        .key("F2")
        .picture("rename");
    drop(story);
}

#[test]
fn closing_during_a_copy_asks_first_and_waits_for_it_to_stop() {
    let mut app = app();
    let (job, end) = Job::held("copying");
    app.job = Some(job);
    let story = Story::new("closing", window(), app)
        .close()
        .sees("Stop and close?")
        .answer("cancel")
        .sees_no("Stop and close?");
    assert!(story.model().closing.is_none() && !story.model().job.as_ref().unwrap().stopping());
    let story = story
        .close()
        .answer("stop")
        .sees_no("Stop and close?")
        .change(|app| {
            app.poll();
        });
    assert!(story.model().job.as_ref().unwrap().stopping() && story.model().closing.is_some());
    end.send(Outcome::default()).unwrap();
    let _ = story.until(still).is_closed();
}

#[test]
fn closing_with_nothing_left_to_do_closes() {
    let _ = Story::new("closing-idle", window(), app())
        .close()
        .is_closed();
}

#[test]
fn a_disk_comes_and_goes_in_the_sidebar_while_the_window_is_open() {
    let mut app = app();
    let all = drives(&app);
    let (send, news) = channel();
    app.news = Some(news);
    send.send(all.clone()).unwrap();
    let story = Story::new("drives", window(), app)
        .until(|app| app.drives.is_some())
        .sees("Stick")
        .sees("New")
        .sees(t("eject"));
    let app = story.model();
    let removable: Vec<_> = (app.places.iter().filter(|p| p.removable))
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(
        removable,
        ["Stick"],
        "only what is mounted and can be taken out"
    );
    let last = app.places.last().unwrap();
    assert_eq!(last.kind, PlaceKind::Trash);
    send.send(all[..1].to_vec()).unwrap();
    let _ = story
        .until(|app| app.drives.as_ref().is_some_and(|d| d.len() == 1))
        .sees("Data")
        .sees_no("Stick")
        .sees_no(t("eject"));
}

#[test]
fn the_trash_shows_and_empties_what_every_disk_has() {
    let mut app = app();
    let disk = tempfile::tempdir().unwrap();
    let theirs = disk.path().join("files");
    fs::create_dir(&theirs).unwrap();
    fs::write(theirs.join("alone.txt"), "x").unwrap();
    let beside = theirs.clone();
    app.folder.beside = Box::new(move || vec![beside.clone()]);
    // The home's own is not made yet.
    app.folder.go(trash_files(&app.sources));
    wait(&mut app);
    assert!(!app.folder.failed());
    let names =
        |app: &App| -> Vec<String> { app.folder.rows.iter().map(|e| e.name.clone()).collect() };
    assert_eq!(names(&app), ["alone.txt"]);
    let from = vec![app.sources.home.join("letter.txt")];
    let data = app.sources.data.clone();
    app.work(Task::Trash { from, data });
    wait(&mut app);
    app.folder.refresh();
    wait(&mut app);
    assert_eq!(names(&app), ["alone.txt", "letter.txt"], "as one folder");
    app.erasing = Some(None);
    app.answered(DialogAnswer::Button("erase".into()));
    wait(&mut app);
    assert!(app.folder.rows.is_empty() && !theirs.join("alone.txt").exists());
}

#[test]
fn files_go_to_and_come_from_other_apps_through_the_clipboard() {
    let app = app();
    let home = app.sources.home.clone();
    let story = Story::new("clipboard", window(), app)
        .change(pick("letter.txt"))
        .key("<Control>x");
    let letter = home.join("letter.txt");
    let cut = story.clipboard(COPIED_FILES).and_then(copied_paths);
    assert_eq!(cut, Some((true, vec![letter.clone()])));
    let list = story.clipboard(URI_LIST).and_then(uri_paths);
    assert_eq!(list, Some(vec![letter.clone()]));
    let path = letter.to_str().unwrap().as_bytes();
    assert_eq!(story.clipboard(TEXT), Some(path));
    // Another app copies something else: what was cut here is not to be pasted any more.
    let notes = home.join("notes.txt");
    let list = copied_files(false, [notes.as_path()]);
    let story = story
        .copied_elsewhere(vec![(COPIED_FILES.into(), list.into_bytes())])
        .sees_no(&tn("held", 1))
        .change(|app| app.folder.go(app.sources.home.join("Documents")))
        .until(still)
        .key("<Control>v")
        .until(still)
        .sees("notes.txt");
    assert!(letter.exists() && notes.exists());
    // What cannot be a file here is said, and nothing is made.
    let far = b"https://example.org/a\r\n".to_vec();
    let story = story
        .copied_elsewhere(vec![(URI_LIST.into(), far)])
        .key("<Control>v")
        .sees(t("not_files"))
        .copied_elsewhere(vec![(TEXT.into(), b"words".to_vec())]);
    assert!(!story.model().offered);
}

#[test]
fn what_was_cut_is_pasted_once() {
    let story = Story::new("cut", window(), app())
        .change(pick("letter.txt"))
        .key("<Control>x")
        .change(|app| app.folder.go(app.sources.home.join("Documents")))
        .until(still)
        .key("<Control>v")
        .until(still)
        .sees("letter.txt");
    assert_eq!(story.clipboard(COPIED_FILES), None);
    assert!(story.model().held.is_none() && !story.model().offered);
}

#[test]
fn a_file_that_cannot_be_read_is_named_and_the_rest_is_copied() {
    use std::os::unix::fs::PermissionsExt;
    let app = app();
    let secret = app.sources.home.join("Pictures/secret");
    fs::write(&secret, "x").unwrap();
    fs::write(app.sources.home.join("Pictures/seen"), "x").unwrap();
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o000)).unwrap();
    let story = Story::new("unreadable", window(), app)
        .change(pick("Pictures"))
        .key("<Control>c")
        .change(|app| app.folder.go(app.sources.home.join("Documents")))
        .until(still)
        .key("<Control>v")
        .until(still)
        .sees("Pictures")
        .sees(&tn("not_copied", 1).replace("{name}", "secret"));
    let copy = story.model().sources.home.join("Documents/Pictures");
    assert!(copy.join("seen").exists() && !copy.join("secret").exists());
}
