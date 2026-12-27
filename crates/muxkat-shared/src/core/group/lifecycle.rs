use super::{App, Arc, Group, Identity, TabId};
#[derive(Debug, PartialEq, Eq)]
pub enum ConnectOutcome<C> {
    Attach(C),
    Pick { choices: Vec<C>, show_frame: bool },
    Waiting,
    MissingTab,
}

#[derive(Debug, PartialEq, Eq)]
pub enum WindowOpenedOutcome<W> {
    /// The tab that waited for the window. `replaced` is the window it had before.
    Activate {
        id: TabId,
        replaced: Option<W>,
    },
    /// A tab whose window had closed got a new one.
    Rebound {
        replaced: Option<W>,
    },
    Ignored,
}

impl<W> Group<W> {
    pub fn connect<C, E>(
        &mut self,
        id: TabId,
        mut matches: impl FnMut(&Arc<App>) -> Result<Vec<C>, E>,
        show_and_launch: impl FnOnce(&App) -> Result<(), E>,
    ) -> Result<ConnectOutcome<C>, E> {
        let Some(tab) = self.tab(id) else {
            return Ok(ConnectOutcome::MissingTab);
        };
        let mut choices = matches(tab.app())?;
        let launched = choices.is_empty();
        if launched {
            show_and_launch(tab.app())?;
            // Shell activation can deliver window events before we can record the pending tab.
            choices = matches(tab.app())?;
        }
        Ok(match choices.len() {
            0 => {
                self.set_pending(id);
                ConnectOutcome::Waiting
            }
            1 => ConnectOutcome::Attach(choices.pop().unwrap()),
            _ => ConnectOutcome::Pick {
                choices,
                show_frame: !launched,
            },
        })
    }

    pub fn window_opened<E>(
        &mut self,
        identity: &Identity,
        frame_visible: bool,
        is_live: impl Fn(&W) -> bool,
        bind: impl FnOnce() -> Result<W, E>,
    ) -> Result<WindowOpenedOutcome<W>, E> {
        if let Some(id) = self.pending_tab()
            && self
                .tab(id)
                .is_some_and(|t| t.app().identity.matches(identity))
        {
            let replaced = self.attach(id, bind()?);
            self.clear_pending();
            return Ok(WindowOpenedOutcome::Activate { id, replaced });
        }
        if frame_visible && let Some(id) = self.find_rebind_candidate(identity, is_live) {
            let replaced = self.attach(id, bind()?);
            return Ok(WindowOpenedOutcome::Rebound { replaced });
        }
        Ok(WindowOpenedOutcome::Ignored)
    }

    pub fn selected_window(&self, group_shown: bool) -> Option<&W> {
        if !group_shown || self.pending_tab().is_some() {
            return None;
        }
        self.tab(self.active_tab()?)?.window()
    }

    pub fn window_focused(&mut self, matches: impl Fn(&W) -> bool) -> bool {
        let Some(id) = self.find_tab_by_window(matches) else {
            return false;
        };
        self.clear_pending();
        self.set_active(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn launched_group() -> (Group<u32>, TabId, Identity) {
        let mut group = Group::default();
        let app = App::from_path("alpha".into(), None);
        let id = group.add_tab(app.clone()).unwrap();
        (group, id, app.identity.clone())
    }

    #[test]
    fn existing_windows_attach_or_prompt_without_launching() {
        let (mut group, id, _) = launched_group();
        for (choices, expected) in [
            (vec![1], ConnectOutcome::Attach(1)),
            (
                vec![1, 2],
                ConnectOutcome::Pick {
                    choices: vec![1, 2],
                    show_frame: true,
                },
            ),
        ] {
            let result = group.connect(id, |_| Ok::<_, ()>(choices.clone()), |_| panic!());
            assert_eq!(result.unwrap(), expected);
            assert_eq!(group.pending_tab(), None);
        }
    }

    #[test]
    fn launch_rescans_once_before_waiting() {
        for (choices, expected) in [
            (vec![], ConnectOutcome::Waiting),
            (vec![1], ConnectOutcome::Attach(1)),
            (
                vec![1, 2],
                ConnectOutcome::Pick {
                    choices: vec![1, 2],
                    show_frame: false,
                },
            ),
        ] {
            let (mut group, id, _) = launched_group();
            let launched = Cell::new(false);
            let mut scans = [vec![], choices].into_iter();
            let result = group.connect(
                id,
                |_| {
                    assert_eq!(launched.get(), scans.len() == 1);
                    Ok::<_, ()>(scans.next().unwrap())
                },
                |_| {
                    launched.set(true);
                    Ok(())
                },
            );
            assert_eq!(result.unwrap(), expected);
            assert_eq!(
                group.pending_tab(),
                (expected == ConnectOutcome::Waiting).then_some(id)
            );
        }
    }

    #[test]
    fn launch_failure_and_removed_tabs_do_not_start_waiting() {
        let (mut group, id, identity) = launched_group();
        assert_eq!(
            group.connect(id, |_| Ok(Vec::<u32>::new()), |_| Err("failed")),
            Err("failed")
        );
        assert_eq!(group.pending_tab(), None);
        group.set_pending(id);
        assert!(group.remove_tab(id).unwrap().is_some());
        assert_eq!(
            group.connect::<u32, ()>(id, |_| panic!(), |_| panic!()),
            Ok(ConnectOutcome::MissingTab)
        );
        assert_eq!(
            group.window_opened::<()>(&identity, true, |_| true, || panic!()),
            Ok(WindowOpenedOutcome::Ignored)
        );
        assert_eq!(group.pending_tab(), None);
    }

    #[test]
    fn pending_launch_takes_priority_and_survives_bind_failure() {
        let (mut group, first, identity) = launched_group();
        assert_eq!(group.attach(first, 1), None);
        group.retain_live(|_| false, |_| {});
        let second = group
            .add_tab(App::new("Second".into(), identity.clone()))
            .unwrap();
        group.set_pending(second);
        assert_eq!(
            group.window_opened(&identity, true, |_| true, || Err("failed")),
            Err("failed")
        );
        assert_eq!(group.pending_tab(), Some(second));
        assert_eq!(
            group.window_opened(&identity, true, |_| true, || Ok::<_, ()>(2)),
            Ok(WindowOpenedOutcome::Activate {
                id: second,
                replaced: None
            })
        );
        assert_eq!(group.pending_tab(), None);
        assert_eq!(group.tab(second).unwrap().window(), Some(&2));
        assert!(group.tab(first).unwrap().is_lost());
    }

    #[test]
    fn only_visible_groups_rebind_and_manual_detach_stays_detached() {
        let (mut group, id, identity) = launched_group();
        assert_eq!(group.attach(id, 1), None);
        group.retain_live(|_| false, |_| {});
        assert_eq!(
            group.window_opened::<()>(&identity, false, |_| true, || panic!()),
            Ok(WindowOpenedOutcome::Ignored)
        );
        assert_eq!(
            group.window_opened(&identity, true, |_| true, || Ok::<_, ()>(2)),
            Ok(WindowOpenedOutcome::Rebound { replaced: None })
        );
        assert_eq!(group.active_tab(), None);
        assert_eq!(group.detach_tab(id), Some(2));
        assert_eq!(
            group.window_opened::<()>(&identity, true, |_| true, || panic!()),
            Ok(WindowOpenedOutcome::Ignored)
        );
    }

    #[test]
    fn focusing_a_member_cancels_pending_activation_but_unrelated_focus_does_not() {
        let (mut group, id, identity) = launched_group();
        let other = group.add_tab(App::from_path("beta".into(), None)).unwrap();
        assert_eq!(group.attach(other, 3), None);
        group.set_active(other);
        group.set_pending(id);
        assert!(!group.window_focused(|&w| w == 4));
        assert_eq!(group.pending_tab(), Some(id));
        assert_eq!(group.selected_window(true), None);
        assert!(group.window_focused(|&w| w == 3));
        assert_eq!(group.selected_window(true), Some(&3));
        assert_eq!(group.selected_window(false), None);
        assert_eq!(
            group.window_opened::<()>(&identity, true, |_| true, || panic!()),
            Ok(WindowOpenedOutcome::Ignored)
        );
    }

    #[test]
    fn a_reopened_app_hands_back_the_window_it_replaces() {
        let (mut group, id, identity) = launched_group();
        assert_eq!(group.attach(id, 1), None);
        assert_eq!(
            group.window_opened(&identity, true, |_| false, || Ok::<_, ()>(2)),
            Ok(WindowOpenedOutcome::Rebound { replaced: Some(1) })
        );
        group.set_pending(id);
        assert_eq!(
            group.window_opened(&identity, true, |_| true, || Ok::<_, ()>(3)),
            Ok(WindowOpenedOutcome::Activate {
                id,
                replaced: Some(2)
            })
        );
    }
}
