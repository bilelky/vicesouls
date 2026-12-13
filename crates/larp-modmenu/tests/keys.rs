//! A player changes a key in the menu, as he does in the game: the key thread's looks at a keyboard, the pages drawn,
//! the file written. One test, in a process of its own: the settings are the process's.

use std::cell::RefCell;

use larp_modmenu::features::{self, FunAction};
use larp_modmenu::keys::Watch;
use larp_modmenu::{is_open, key_event, view};

const ENTER: u16 = 0x0D;
const DOWN: u16 = 0x28;
const BACK: u16 = 0x08;
const ESCAPE: u16 = 0x1B;
const F4: u16 = 0x73;
const SHIFT: u16 = 0x10;
const CTRL: u16 = 0x11;
const G: u16 = 0x47;

struct Board {
    down: RefCell<Vec<u16>>,
    watch: RefCell<Watch>,
}

impl Board {
    fn look(&self) {
        let pressed = self.watch.borrow_mut().look(true, |vk| self.down.borrow().contains(&vk));
        for key in pressed {
            key_event(key);
        }
    }

    /// The keys go down one after the other, then up.
    fn press(&self, keys: &[u16]) {
        for k in keys {
            self.down.borrow_mut().push(*k);
            self.look();
        }
        self.down.borrow_mut().clear();
        self.look();
    }

    fn go_to(&self, line: &str) {
        for _ in 0..60 {
            if shown().iter().any(|l| l.starts_with('>') && l[1..].trim_start().starts_with(line)) {
                return;
            }
            self.press(&[DOWN]);
        }
        panic!("no line {line}:\n{}", shown().join("\n"));
    }
}

fn shown() -> Vec<String> {
    view().map(|v| v.lines.into_iter().map(|l| l.0).collect()).unwrap_or_default()
}

fn says(text: &str) -> bool {
    shown().iter().any(|l| l.contains(text))
}

#[test]
fn a_key_is_changed_in_the_menu_and_kept() {
    let file = std::env::temp_dir().join(format!("vicesouls-keys-{}.toml", std::process::id()));
    let _ = std::fs::remove_file(&file);
    // SAFETY: the only test of this process, before anything reads them.
    unsafe {
        std::env::set_var("LARP_MOD_MENU", "1");
        std::env::set_var("LARP_MOD_KEYS", &file);
    }
    let board = Board { down: RefCell::default(), watch: RefCell::default() };
    board.look();

    board.press(&[F4]);
    board.go_to("CHARACTERS");
    board.press(&[ENTER]);
    board.go_to("GOJO SATORU");
    board.press(&[ENTER]);
    assert!(features::skin_on());
    board.go_to("GOJO, HIS TECHNIQUES");
    board.press(&[ENTER]);
    board.go_to("KEYS");
    board.press(&[ENTER]);
    board.go_to("BLUE");
    let first = shown().into_iter().find(|l| l.starts_with("> BLUE")).unwrap();
    println!("{}", shown().join("\n"));

    // Escape leaves the key as it is and the menu open; a key of the menu is refused; Shift alone is waited on.
    board.press(&[ENTER]);
    assert!(says("PRESS A KEY"), "{:?}", shown());
    println!("{}", shown().join("\n"));
    board.press(&[ESCAPE]);
    assert!(is_open() && says(&first) && !says("PRESS A KEY"));
    board.press(&[ENTER]);
    board.press(&[DOWN]);
    assert!(says("TAKE ANOTHER") && says("< PRESS A KEY >"));
    // Held from before, then G: a key already down when the wait began is not the choice.
    board.press(&[G]);
    assert!(says("BLUE : G (SHIFT, CTRL TOO)"), "{:?}", shown());
    board.go_to("MAX BLUE");
    board.press(&[ENTER]);
    board.press(&[CTRL, SHIFT, G]);
    assert!(says("MAX BLUE : CTRL+SHIFT+G"), "{:?}", shown());
    println!("{}", shown().join("\n"));
    let text = std::fs::read_to_string(&file).unwrap();
    for line in ["blue = \"G\"", "quick-blue = \"SHIFT+G\"", "max-blue = \"CTRL+SHIFT+G\""] {
        assert!(text.contains(line), "{text}");
    }
    // The character's page says them too.
    board.press(&[BACK]);
    assert!(says("QUICK BLUE        SHIFT+G"), "{}", shown().join("\n"));

    // Menu closed: G is BLUE, W nothing; running (Shift), G is what Shift + G is.
    board.press(&[F4]);
    assert!(!is_open());
    let asked = || features::take_fun();
    asked();
    board.press(&[G]);
    assert_eq!(asked(), 1 << FunAction::GojoBlue as u32);
    board.press(&[SHIFT, G]);
    assert_eq!(asked(), 1 << FunAction::GojoBlueBlast as u32);
    board.press(&[0x5A]);
    board.press(&[0x57]);
    board.press(&[0x59]);
    assert_eq!(asked(), 0, "the first key is free again");

    // The first keys back: nothing left in the file.
    board.press(&[F4]);
    board.go_to("KEYS");
    board.press(&[ENTER]);
    board.go_to("DEFAULT KEYS");
    board.press(&[ENTER]);
    assert!(!std::fs::read_to_string(&file).unwrap().contains('['));

    // GOKU, from SETTINGS: a technique of his panel moved, read while held as the one before was.
    board.press(&[BACK]);
    board.press(&[BACK]);
    board.go_to("GOKU");
    board.press(&[ENTER]);
    board.press(&[BACK]);
    board.go_to("SETTINGS");
    board.press(&[ENTER]);
    board.go_to("KEYS OF THE FIGHTERS");
    board.press(&[ENTER]);
    board.go_to("DASH / DODGE");
    board.press(&[ENTER]);
    board.press(&[G]);
    assert!(says("DASH / DODGE : G"), "{}", shown().join("\n"));
    board.press(&[F4]);
    let held = |k: u8| {
        features::move_keys_in(|vk| vk == k);
        let now = features::fight_held();
        features::move_keys_in(|_| false);
        now
    };
    let dash = held(G as u8);
    assert!(dash != 0 && held(0x4E) == 0, "G dashes, N is the game's again");
    assert_eq!(features::fight_held(), 0);
    let _ = std::fs::remove_file(&file);
}
