//! Tabs and the terminal grid in each tab.
use serde::Serialize;

pub const MAX_PANES: usize = 6;
const MAX_NAME: usize = 40;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Tab { pub id: u32, pub panes: Vec<u32>, pub name: Option<String> }

#[derive(Serialize, Clone, Debug, Default)]
pub struct Workspace { pub tabs: Vec<Tab>, pub active: u32, #[serde(skip)] last_id: u32 }

impl Workspace {
    pub fn new_tab(&mut self) -> u32 {
        let (tab, pane) = (self.next(), self.next());
        self.tabs.push(Tab { id: tab, panes: vec![pane], name: None });
        self.active = tab;
        pane
    }
    pub fn split(&mut self, tab: u32) -> Option<u32> {
        let pane = self.last_id + 1;
        let t = self.tabs.iter_mut().find(|t| t.id == tab && t.panes.len() < MAX_PANES)?;
        t.panes.push(pane);
        self.last_id = pane;
        Some(pane)
    }
    pub fn close(&mut self, pane: u32) {
        let Some(i) = self.tabs.iter().position(|t| t.panes.contains(&pane)) else { return };
        self.tabs[i].panes.retain(|p| *p != pane);
        if !self.tabs[i].panes.is_empty() {
            return;
        }
        let gone = self.tabs.remove(i).id;
        if self.active == gone {
            let near = self.tabs.get(i.saturating_sub(1));
            self.active = near.map_or(0, |t| t.id);
        }
    }
    /// An empty name removes the name.
    pub fn rename(&mut self, tab: u32, name: &str) {
        let name: String = name.trim().chars().take(MAX_NAME).collect();
        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab) {
            t.name = (!name.is_empty()).then_some(name);
        }
    }

    pub fn activate(&mut self, tab: u32) {
        if self.tabs.iter().any(|t| t.id == tab) {
            self.active = tab;
        }
    }

    fn next(&mut self) -> u32 {
        self.last_id += 1;
        self.last_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_tab_becomes_active_with_one_pane() {
        let mut w = Workspace::default();
        let pane = w.new_tab();
        assert_eq!(w.tabs.len(), 1);
        assert_eq!(w.tabs[0].panes, vec![pane]);
        assert_eq!(w.active, w.tabs[0].id);
    }

    #[test]
    fn split_stops_at_six_panes() {
        let mut w = Workspace::default();
        w.new_tab();
        let tab = w.active;
        for _ in 1..MAX_PANES { assert!(w.split(tab).is_some()); }
        assert_eq!(w.split(tab), None);
        assert_eq!(w.tabs[0].panes.len(), 6);
    }

    #[test]
    fn closing_last_pane_removes_tab_and_activates_neighbour() {
        let mut w = Workspace::default();
        w.new_tab();
        let first = w.active;
        let pane = w.new_tab();
        w.close(pane);
        assert_eq!(w.tabs.len(), 1);
        assert_eq!(w.active, first);
    }

    #[test]
    fn tabs_can_be_named_and_an_empty_name_clears_it() {
        let mut w = Workspace::default();
        w.new_tab();
        let tab = w.active;
        w.rename(tab, "  server  ");
        assert_eq!(w.tabs[0].name.as_deref(), Some("server"));
        w.rename(tab, &"é".repeat(60));
        assert_eq!(w.tabs[0].name.as_ref().unwrap().chars().count(), 40);
        w.rename(tab, "   ");
        assert_eq!(w.tabs[0].name, None);
    }

    #[test]
    fn activate_ignores_unknown_tab() {
        let mut w = Workspace::default();
        w.new_tab();
        let tab = w.active;
        w.activate(999);
        assert_eq!(w.active, tab);
    }
}
