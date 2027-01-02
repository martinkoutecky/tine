//! What the user has chosen for which words in the box to jump (chapter 07): among names that fit equally well, those he
//! chose repeatedly for these words come first. Kept with the arrangement, on this device; it can be switched off, which
//! forgets it.
use page::name_key;
use serde::{Deserialize, Serialize};

/// So many choices are remembered; the oldest go.
const MOST: usize = 500;
/// So often makes a habit.
const REPEATEDLY: u32 = 2;

/// The latest first.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Habits(Vec<Choice>);

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Choice {
    typed: String,
    name: String,
    times: u32,
}

impl Habits {
    pub(crate) fn chose(&mut self, typed: &str, name: String) {
        let typed = name_key(typed);
        let is_it = |c: &Choice| c.typed == typed && name_key(&c.name) == name_key(&name);
        let times = self.0.iter().position(is_it).map_or(0, |at| self.0.remove(at).times);
        self.0.insert(0, Choice { typed, name, times: times.saturating_add(1) });
        self.0.truncate(MOST);
    }

    /// The most often chosen first.
    pub(crate) fn for_words(&self, typed: &str) -> Vec<String> {
        let typed = name_key(typed);
        let mut all: Vec<&Choice> = self.0.iter().filter(|c| c.typed == typed && c.times >= REPEATEDLY).collect();
        all.sort_by_key(|c| std::cmp::Reverse(c.times)); // among equals the latest
        all.into_iter().map(|c| c.name.clone()).collect()
    }

    pub(crate) fn deleted(&mut self, page: &str) {
        self.0.retain(|c| name_key(&c.name) != name_key(page));
    }

    /// All at once: of `A -> B` and `B -> C` each name follows one.
    pub(crate) fn renamed(&mut self, renamed: &[(String, String)]) {
        for choice in &mut self.0 {
            let key = name_key(&choice.name);
            if let Some((_, new)) = renamed.iter().find(|(old, _)| name_key(old) == key) {
                choice.name.clone_from(new);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_chosen_twice_for_these_words_is_a_habit() {
        let mut habits = Habits::default();
        habits.chose("har", "Harbour".into());
        assert_eq!(habits.for_words("har"), [""; 0], "once is none");
        habits.chose(" Har", "harbour".into());
        assert_eq!(habits.for_words("har"), ["harbour"], "in whatever spelling");
        assert_eq!(habits.for_words("harb"), [""; 0], "for other words it says nothing");
        (0..3).for_each(|_| habits.chose("har", "Hard rain".into()));
        assert_eq!(habits.for_words("har"), ["Hard rain", "harbour"]);
        habits.renamed(&[("Harbour".into(), "Port".into()), ("Port".into(), "Elsewhere".into())]);
        assert_eq!(habits.for_words("har"), ["Hard rain", "Port"]);
        habits.renamed(&[("port".into(), "harbour".into())]);
        habits.deleted("Hard Rain");
        assert_eq!(habits.for_words("har"), ["harbour"]);
        (0..MOST).for_each(|n| habits.chose("x", n.to_string()));
        assert_eq!(habits.for_words("har"), [""; 0], "the oldest go");
    }
}
