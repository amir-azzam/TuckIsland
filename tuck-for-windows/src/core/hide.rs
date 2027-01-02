//! When the taskbar is to be seen, without Windows.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State { #[default] Off, Hidden, /** called up by the user */ Peek }

/// What came to the front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Front {
    /// The taskbar or its overflow, with the Win key held (Win+B, Win+T).
    Called,
    /// The taskbar's own menus and flyouts.
    Shell,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// `way_back`: the guard runs and the key is ours. Without both, nothing is hidden.
    On { way_back: bool },
    Off,
    Key,
    /// Windows showed a taskbar.
    Reshown,
    Front(Front),
    /// Explorer started anew, a screen came or went, the PC woke.
    Changed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do { Nothing, Hide, Show, /** show, and give it the keyboard */ Call }

pub fn step(s: State, e: Event) -> (State, Do) {
    use State::*;
    match (s, e) {
        (_, Event::On { way_back: true }) => (Hidden, Do::Hide),
        (_, Event::On { way_back: false } | Event::Off) => (Off, Do::Show),
        (Off, _) => (Off, Do::Nothing),
        (Hidden, Event::Key) => (Peek, Do::Call),
        (Peek, Event::Key) => (Hidden, Do::Hide),
        (Hidden, Event::Reshown | Event::Changed) => (Hidden, Do::Hide),
        (Peek, Event::Changed) => (Peek, Do::Show),
        (Hidden, Event::Front(Front::Called)) => (Peek, Do::Show),
        (Peek, Event::Front(Front::Other)) => (Hidden, Do::Hide),
        (s, _) => (s, Do::Nothing),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Event::*;
    fn run(events: &[Event]) -> (State, Vec<Do>) { events.iter().fold((State::Off, vec![]), |(s, mut d), &e| { let (n, x) = step(s, e); d.push(x); (n, d) }) }

    #[test] fn nothing_is_hidden_without_a_way_back() {
        assert_eq!(run(&[On { way_back: false }, Reshown, Changed, Key]), (State::Off, vec![Do::Show, Do::Nothing, Do::Nothing, Do::Nothing]));
    }
    #[test] fn the_key_calls_it_and_sends_it_away() {
        assert_eq!(run(&[On { way_back: true }, Key, Reshown, Key]), (State::Hidden, vec![Do::Hide, Do::Call, Do::Nothing, Do::Hide]));
    }
    #[test] fn it_leaves_when_another_program_is_in_front() {
        let (s, d) = run(&[On { way_back: true }, Front(super::Front::Called), Front(super::Front::Shell), Front(super::Front::Other)]);
        assert_eq!((s, d), (State::Hidden, vec![Do::Hide, Do::Show, Do::Nothing, Do::Hide]));
        assert_eq!(run(&[On { way_back: true }, Front(super::Front::Shell)]).0, State::Hidden, "focus falling on it by itself does not call it");
    }
    #[test] fn explorer_screens_and_sleep() {
        assert_eq!(run(&[On { way_back: true }, Changed, Reshown]).1, vec![Do::Hide, Do::Hide, Do::Hide]);
        assert_eq!(run(&[On { way_back: true }, Key, Changed]).1[2], Do::Show);
    }
    #[test] fn off_shows_it_from_everywhere() {
        for s in [State::Off, State::Hidden, State::Peek] { assert_eq!(step(s, Off), (State::Off, Do::Show)); }
    }
}
