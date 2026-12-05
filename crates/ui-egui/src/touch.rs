//! Fingers and pens on the glass (issues #667 and #670).
//!
//! The window layer turns the first contact on a touch screen into a mouse: a finger that comes
//! down presses the primary button where it lands, and its drag is a mouse drag. On the page that
//! made one finger select text and move note boxes in Type, and ink in Draw. A tablet user
//! expects a finger to move the page and a pen to write.
//!
//! [`Router`] stands between the window layer and egui, once a frame, and decides what each
//! contact is. It only reads and rewrites the frame's input events; nothing is guessed from
//! timing alone.
//!
//! - A finger holds its press back where a drag pans or where a tap could enter Type.
//!   If it lifts without travelling, it was a
//!   tap. In Type the press and release go through together and place the caret. On editable
//!   text with an ink tool in hand, the tap enters Type without passing a button to the tool.
//!   If the finger travels, its moves either pan the page, with trackpad-style phases, or go
//!   to the original tool with the press at the point of contact. A long press in Type still
//!   lets the finger act as a mouse to select. In pen-only Draw, holding on the page keeps
//!   the finger available to pan.
//! - A second finger turns a held or panning finger into a two-finger gesture: egui's own pinch
//!   and two-finger scroll take it from there.
//! - A pen (a contact that reports a force) always writes. Every finger on the glass when it
//!   comes down, and every finger that comes down while it is down, is a palm: it is cancelled
//!   and goes no further until it lifts. When a finger was there first, the window layer follows
//!   that finger and not the pen, so the pen's pointer is made here.
//!
//! Elsewhere (the ribbon, menus, dialogs), and for a mouse, nothing changes.

use egui::{Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchId, TouchPhase, Vec2};

/// How far a finger travels, in points, before it is a pan rather than a tap: egui's own click
/// distance, so whatever egui would still take for a click stays a tap here.
pub const SLOP: f32 = 6.0;

/// How long, in seconds, a finger held still waits before its press goes through as a mouse's.
pub const LONG_PRESS: f64 = 0.5;

/// What a finger drag does where the contact began.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Drag {
    Pointer,
    Ink,
    Pan,
    PanOrClick,
}

impl Drag {
    fn pans(self) -> bool {
        matches!(self, Self::Pan | Self::PanOrClick)
    }
}

/// What one finger on the glass is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Finger {
    /// Down where the target distinguishes a tap from a drag. The press and its modifiers are
    /// held back; `None` when the window layer did not press for it.
    Held { start: Pos2, since: f64, press: Option<Modifiers>, drag: Drag, type_tap: bool },
    /// Travelled: its moves are scroll moves.
    Panning { last: Pos2 },
    /// One of two or more fingers: egui's gesture code has it, and its button never goes out.
    Gesture,
    /// A palm under a pen: nothing of it goes further until it lifts.
    Palm,
    /// As the window layer sends it: a mouse.
    Mouse { last: Pos2, ink_start: Option<Pos2> },
}

/// The pen on the glass.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pen {
    id: TouchId,
    /// Whether the window layer follows a finger, so the pen's pointer is made here. `None`
    /// until the events after the pen's first contact say.
    made: Option<bool>,
}

/// What happens to the pointer events that follow a touch in the frame's events: the window
/// layer sends a touch's own pointer events straight after it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Follow {
    /// They go through.
    Pass,
    /// None of them go through.
    Drop,
    /// Moves (and the pointer leaving) go through, buttons do not.
    MovesOnly,
    /// Moves go through; the press is kept on this finger until it is a tap or a long press.
    Hold(TouchId),
    /// The pen's first contact: whether the window layer presses for it decides who makes its
    /// pointer.
    PenStart(Pos2),
    /// The pen, followed by the window layer.
    PenPass,
}

/// Decides, frame by frame, what each contact on the glass is. See the module documentation.
#[derive(Clone, Debug, Default)]
pub struct Router {
    fingers: Vec<(TouchId, Finger)>,
    pen: Option<Pen>,
    finger_has_inked: bool,
}

impl Router {
    /// Rewrites a frame's input and returns a short finger tap on editable text, if any.
    /// The target says what a finger drag does there and whether a tap enters Type.
    pub(crate) fn route(&mut self, events: &mut Vec<Event>, time: f64, target: impl Fn(Pos2) -> (Drag, bool)) -> Option<Pos2> {
        let mut tap_to_type = None;
        let input = std::mem::take(events);
        let mut out = Vec::with_capacity(input.len() + 4);
        let mut follow = Follow::Pass;
        for event in input {
            match event {
                Event::Touch { id, phase, pos, force, .. } => {
                    self.settle_pen(&mut follow, &mut out);
                    let pen = force.is_some() || self.pen.is_some_and(|p| p.id == id);
                    follow = if pen {
                        tap_to_type = None;
                        self.pen_touch(event, id, phase, pos, &mut out)
                    } else {
                        if phase == TouchPhase::Start {
                            tap_to_type = None;
                        }
                        self.finger_touch(event, id, phase, pos, time, &target, &mut tap_to_type, &mut out)
                    };
                }
                Event::PointerMoved(_) | Event::PointerButton { .. } | Event::PointerGone => {
                    let pointer = matches!(event, Event::PointerMoved(_) | Event::PointerGone);
                    match follow {
                        Follow::Pass | Follow::PenPass => out.push(event),
                        Follow::Drop => {}
                        Follow::MovesOnly => {
                            if pointer {
                                out.push(event);
                            }
                        }
                        Follow::Hold(id) => {
                            if let Event::PointerButton { pressed: true, button: PointerButton::Primary, modifiers, .. } = event {
                                if let Some((_, Finger::Held { press, .. })) = self.fingers.iter_mut().find(|(f, _)| *f == id) {
                                    *press = Some(modifiers);
                                }
                            } else {
                                out.push(event);
                            }
                        }
                        Follow::PenStart(_) => {
                            // The window layer presses for the pen: it follows the pen itself.
                            if let Some(pen) = self.pen.as_mut() {
                                pen.made = Some(false);
                            }
                            follow = Follow::PenPass;
                            out.push(event);
                        }
                    }
                }
                other => {
                    self.settle_pen(&mut follow, &mut out);
                    follow = Follow::Pass;
                    out.push(other);
                }
            }
        }
        self.settle_pen(&mut follow, &mut out);
        // A finger still held still after this frame's moves, for long enough, is a mouse from
        // now on: its press goes out where it came down. Its moves are read first, so a finger
        // that travelled pans however long the frame was.
        for (_, finger) in &mut self.fingers {
            if let Finger::Held { start, since, press, drag, .. } = *finger
                && drag != Drag::Pan
                && time - since >= LONG_PRESS
            {
                if let Some(modifiers) = press {
                    out.push(Event::PointerMoved(start));
                    out.push(press_event(start, true, modifiers));
                }
                *finger = Finger::Mouse { last: start, ink_start: (drag == Drag::Ink && press.is_some()).then_some(start) };
            }
        }
        *events = out;
        tap_to_type
    }

    /// A text gesture begun in the old editor must not become a tap or ink in its replacement.
    pub(crate) fn cancel_text_taps(&mut self) {
        for (_, finger) in &mut self.fingers {
            if matches!(finger, Finger::Held { type_tap: true, .. }) {
                *finger = Finger::Gesture;
            }
        }
    }

    /// A finger has been used to draw in this window, so keep that available when a pen arrives.
    pub(crate) fn finger_has_inked(&self) -> bool {
        self.finger_has_inked
    }

    /// Whether any finger is on the glass now, a palm included.
    pub fn fingers_down(&self) -> bool {
        !self.fingers.is_empty()
    }

    /// When a finger held still turns into a mouse, if one is held: the window needs a frame
    /// then, even when nothing else happens.
    pub fn wakes_at(&self) -> Option<f64> {
        self.fingers
            .iter()
            .filter_map(|(_, f)| match f {
                Finger::Held { since, drag, .. } if *drag != Drag::Pan => Some(since + LONG_PRESS),
                _ => None,
            })
            .reduce(f64::min)
    }

    /// After a pen's first contact, once nothing of the window layer's followed it: the window
    /// layer follows a finger, so the pen's pointer is made here from now on.
    fn settle_pen(&mut self, follow: &mut Follow, out: &mut Vec<Event>) {
        if let Follow::PenStart(at) = *follow {
            if let Some(pen) = self.pen.as_mut() {
                pen.made = Some(true);
            }
            out.push(Event::PointerMoved(at));
            out.push(press_event(at, true, Modifiers::NONE));
            *follow = Follow::Drop;
        }
    }

    fn finger(&self, id: TouchId) -> Option<Finger> {
        self.fingers.iter().find(|(f, _)| *f == id).map(|(_, state)| *state)
    }

    fn set(&mut self, id: TouchId, state: Finger) {
        match self.fingers.iter_mut().find(|(f, _)| *f == id) {
            Some((_, s)) => *s = state,
            None => self.fingers.push((id, state)),
        }
    }

    fn remove(&mut self, id: TouchId) {
        self.fingers.retain(|(f, _)| *f != id);
    }

    #[allow(clippy::too_many_arguments)]
    fn finger_touch(
        &mut self,
        event: Event,
        id: TouchId,
        phase: TouchPhase,
        pos: Pos2,
        time: f64,
        target: &impl Fn(Pos2) -> (Drag, bool),
        tap_to_type: &mut Option<Pos2>,
        out: &mut Vec<Event>,
    ) -> Follow {
        // Under a pen every finger is a palm.
        if self.pen.is_some() {
            match phase {
                TouchPhase::Start => self.set(id, Finger::Palm),
                TouchPhase::End | TouchPhase::Cancel => self.remove(id),
                TouchPhase::Move => {}
            }
            return Follow::Drop;
        }
        let state = self.finger(id);
        match phase {
            TouchPhase::Start => {
                let others = self.fingers.iter().any(|(_, f)| matches!(f, Finger::Held { .. } | Finger::Panning { .. } | Finger::Gesture));
                out.push(event);
                if others {
                    // A second finger: the first one's pan, if it had begun, stops where it is,
                    // and egui's own two-finger gesture has them both.
                    for (_, finger) in &mut self.fingers {
                        match finger {
                            Finger::Panning { .. } => {
                                out.push(wheel(Vec2::ZERO, TouchPhase::Cancel));
                                *finger = Finger::Gesture;
                            }
                            Finger::Held { .. } => *finger = Finger::Gesture,
                            _ => {}
                        }
                    }
                    self.set(id, Finger::Gesture);
                    return Follow::MovesOnly;
                }
                let (drag, type_tap) = target(pos);
                if drag.pans() || type_tap {
                    self.set(id, Finger::Held { start: pos, since: time, press: None, drag, type_tap });
                    Follow::Hold(id)
                } else {
                    self.set(id, Finger::Mouse { last: pos, ink_start: (drag == Drag::Ink).then_some(pos) });
                    Follow::Pass
                }
            }
            TouchPhase::Move => match state {
                Some(Finger::Held { start, drag, press, .. }) if start.distance(pos) > SLOP => {
                    out.push(event);
                    if drag.pans() {
                        out.push(wheel(Vec2::ZERO, TouchPhase::Start));
                        out.push(wheel(pos - start, TouchPhase::Move));
                        self.set(id, Finger::Panning { last: pos });
                        return Follow::MovesOnly;
                    }
                    if let Some(modifiers) = press {
                        out.push(Event::PointerMoved(start));
                        out.push(press_event(start, true, modifiers));
                        self.finger_has_inked |= drag == Drag::Ink;
                    }
                    self.set(id, Finger::Mouse { last: pos, ink_start: None });
                    Follow::Pass
                }
                Some(Finger::Held { .. }) => {
                    out.push(event);
                    Follow::Hold(id)
                }
                Some(Finger::Panning { last }) => {
                    out.push(event);
                    out.push(wheel(pos - last, TouchPhase::Move));
                    self.set(id, Finger::Panning { last: pos });
                    Follow::MovesOnly
                }
                Some(Finger::Gesture) => {
                    out.push(event);
                    Follow::MovesOnly
                }
                Some(Finger::Palm) => Follow::Drop,
                Some(Finger::Mouse { ink_start, .. }) => {
                    out.push(event);
                    self.finger_has_inked |= ink_start.is_some_and(|start| start.distance(pos) > SLOP);
                    self.set(id, Finger::Mouse { last: pos, ink_start });
                    Follow::Pass
                }
                None => {
                    out.push(event);
                    Follow::Pass
                }
            },
            TouchPhase::End | TouchPhase::Cancel => {
                self.remove(id);
                let lifted = phase == TouchPhase::End;
                match state {
                    Some(Finger::Held { start, since, press, drag, type_tap }) => {
                        out.push(event);
                        let Some(modifiers) = press.filter(|_| lifted) else { return Follow::MovesOnly };
                        let short = time - since < LONG_PRESS && start.distance(pos) <= SLOP;
                        if type_tap && short {
                            *tap_to_type = Some(start);
                            return Follow::MovesOnly;
                        }
                        if drag == Drag::Pan {
                            return Follow::MovesOnly;
                        }
                        // Without a Type gesture, return the held press to the original tool.
                        out.push(press_event(start, true, modifiers));
                        Follow::Pass
                    }
                    Some(Finger::Panning { .. }) => {
                        out.push(event);
                        out.push(wheel(Vec2::ZERO, if lifted { TouchPhase::End } else { TouchPhase::Cancel }));
                        Follow::MovesOnly
                    }
                    Some(Finger::Gesture) => {
                        out.push(event);
                        Follow::MovesOnly
                    }
                    Some(Finger::Palm) => Follow::Drop,
                    Some(Finger::Mouse { .. }) | None => {
                        out.push(event);
                        Follow::Pass
                    }
                }
            }
        }
    }

    fn pen_touch(&mut self, event: Event, id: TouchId, phase: TouchPhase, pos: Pos2, out: &mut Vec<Event>) -> Follow {
        match phase {
            TouchPhase::Start => {
                // Every finger on the glass is a palm now. egui is told each has gone, so its
                // two-finger gestures do not take the pen and a palm for a pinch.
                let mut fingers = std::mem::take(&mut self.fingers);
                for (finger_id, finger) in &mut fingers {
                    match *finger {
                        Finger::Panning { last } => {
                            out.push(wheel(Vec2::ZERO, TouchPhase::Cancel));
                            out.push(touch_event(*finger_id, TouchPhase::Cancel, last));
                        }
                        Finger::Mouse { last, .. } => {
                            // A finger that was drawing or dragging lets go where it is, so its
                            // stroke does not run on to where the pen came down.
                            out.push(press_event(last, false, Modifiers::NONE));
                            out.push(Event::PointerGone);
                            out.push(touch_event(*finger_id, TouchPhase::Cancel, last));
                        }
                        Finger::Held { start, .. } => out.push(touch_event(*finger_id, TouchPhase::Cancel, start)),
                        Finger::Gesture | Finger::Palm => {}
                    }
                    *finger = Finger::Palm;
                }
                self.fingers = fingers;
                self.pen = Some(Pen { id, made: None });
                out.push(event);
                Follow::PenStart(pos)
            }
            TouchPhase::Move | TouchPhase::End | TouchPhase::Cancel => {
                let made = self.pen.is_some_and(|p| p.id == id && p.made == Some(true));
                if matches!(phase, TouchPhase::End | TouchPhase::Cancel) && self.pen.is_some_and(|p| p.id == id) {
                    self.pen = None;
                }
                out.push(event);
                if !made {
                    return Follow::Pass;
                }
                match phase {
                    TouchPhase::Move => out.push(Event::PointerMoved(pos)),
                    _ => {
                        out.push(press_event(pos, false, Modifiers::NONE));
                        out.push(Event::PointerGone);
                    }
                }
                Follow::Drop
            }
        }
    }
}

fn press_event(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers }
}

fn touch_event(id: TouchId, phase: TouchPhase, pos: Pos2) -> Event {
    Event::Touch { device_id: egui::TouchDeviceId(0), id, phase, pos, force: None }
}

/// A finger's pan, as a trackpad's scroll: the page follows the finger, and coasts on once it
/// lifts with the `End` phase.
fn wheel(delta: Vec2, phase: TouchPhase) -> Event {
    Event::MouseWheel { unit: MouseWheelUnit::Point, delta, phase, modifiers: Modifiers::NONE, source: MouseWheelSource::Trackpad }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One contact, with the pointer events the window layer (egui-winit) sends for the contact
    /// it follows: a move and a press as it starts, a move as it moves, a release and the
    /// pointer leaving as it lifts, and only the pointer leaving when it is cancelled.
    fn contact(id: u64, phase: TouchPhase, pos: Pos2, force: Option<f32>, followed: bool) -> Vec<Event> {
        let mut events = vec![Event::Touch { device_id: egui::TouchDeviceId(0), id: TouchId(id), phase, pos, force }];
        if followed {
            match phase {
                TouchPhase::Start => {
                    events.push(Event::PointerMoved(pos));
                    events.push(press_event(pos, true, Modifiers::NONE));
                }
                TouchPhase::Move => events.push(Event::PointerMoved(pos)),
                TouchPhase::End => {
                    events.push(press_event(pos, false, Modifiers::NONE));
                    events.push(Event::PointerGone);
                }
                TouchPhase::Cancel => events.push(Event::PointerGone),
            }
        }
        events
    }

    fn finger(phase: TouchPhase, pos: Pos2) -> Vec<Event> {
        contact(1, phase, pos, None, true)
    }

    fn presses(events: &[Event]) -> Vec<(Pos2, bool)> {
        events
            .iter()
            .filter_map(|e| match e {
                Event::PointerButton { pos, pressed, .. } => Some((*pos, *pressed)),
                _ => None,
            })
            .collect()
    }

    fn wheels(events: &[Event]) -> Vec<(Vec2, TouchPhase)> {
        events
            .iter()
            .filter_map(|e| match e {
                Event::MouseWheel { delta, phase, .. } => Some((*delta, *phase)),
                _ => None,
            })
            .collect()
    }

    fn routed(router: &mut Router, mut events: Vec<Event>, time: f64, pans: bool) -> Vec<Event> {
        let _ = router.route(&mut events, time, |_| (if pans { Drag::PanOrClick } else { Drag::Pointer }, false));
        events
    }

    const AT: Pos2 = Pos2::new(200.0, 300.0);

    #[test]
    fn a_finger_drag_from_text_replays_its_original_ink_point() {
        let mut r = Router::default();
        let mut down = finger(TouchPhase::Start, AT);
        assert_eq!(r.route(&mut down, 0.0, |_| (Drag::Ink, true)), None);
        assert!(presses(&down).is_empty());

        let end = AT + Vec2::new(20.0, 0.0);
        let mut moved = finger(TouchPhase::Move, end);
        assert_eq!(r.route(&mut moved, 0.1, |_| (Drag::Ink, true)), None);
        assert!(matches!(moved.as_slice(), [
            Event::Touch { .. },
            Event::PointerMoved(start),
            Event::PointerButton { pos, pressed: true, .. },
            Event::PointerMoved(next),
        ] if *start == AT && *pos == AT && *next == end));
        assert!(r.finger_has_inked());
    }

    #[test]
    fn a_text_contact_cannot_continue_into_a_replacement_editor() {
        let mut r = Router::default();
        let target = |_| (Drag::Ink, true);
        let mut down = finger(TouchPhase::Start, AT);
        r.route(&mut down, 0.0, target);
        r.cancel_text_taps();
        let mut up = finger(TouchPhase::End, AT);
        assert_eq!(r.route(&mut up, 0.1, target), None);
        assert!(presses(&up).is_empty());
    }

    #[test]
    fn a_new_finger_contact_cancels_a_type_tap_in_the_same_frame() {
        let mut r = Router::default();
        let target = |point| (Drag::Ink, point == AT);
        let mut down = finger(TouchPhase::Start, AT);
        r.route(&mut down, 0.0, target);
        let blank = AT + Vec2::new(30.0, 0.0);
        let mut next_frame = finger(TouchPhase::End, AT);
        next_frame.extend(contact(2, TouchPhase::Start, blank, None, true));
        assert_eq!(r.route(&mut next_frame, 0.1, target), None);
        assert_eq!(presses(&next_frame), vec![(blank, true)]);
    }

    #[test]
    fn a_tap_where_fingers_pan_is_a_click_where_it_came_down() {
        let mut r = Router::default();
        let down = routed(&mut r, finger(TouchPhase::Start, AT), 0.0, true);
        assert!(presses(&down).is_empty(), "the press is held back: {down:?}");
        assert!(down.iter().any(|e| matches!(e, Event::PointerMoved(_))), "the pointer still moves there");
        let wobble = AT + Vec2::new(2.0, 1.0);
        let moved = routed(&mut r, finger(TouchPhase::Move, wobble), 0.05, true);
        assert!(wheels(&moved).is_empty(), "a wobble is not a pan");
        let up = routed(&mut r, finger(TouchPhase::End, wobble), 0.1, true);
        assert_eq!(presses(&up), vec![(AT, true), (wobble, false)], "the press, then the release: a click");
        assert!(!r.fingers_down());
    }

    #[test]
    fn a_drag_where_fingers_pan_scrolls_and_never_presses() {
        let mut r = Router::default();
        let mut all = routed(&mut r, finger(TouchPhase::Start, AT), 0.0, true);
        for n in 1..=4 {
            all.extend(routed(&mut r, finger(TouchPhase::Move, AT + Vec2::new(0.0, -10.0 * n as f32)), 0.02 * n as f64, true));
        }
        all.extend(routed(&mut r, finger(TouchPhase::End, AT + Vec2::new(0.0, -40.0)), 0.1, true));
        assert!(presses(&all).is_empty(), "no press and no release reach the page: {all:?}");
        let w = wheels(&all);
        assert_eq!(w.first().map(|(_, p)| *p), Some(TouchPhase::Start));
        assert_eq!(w.last().map(|(_, p)| *p), Some(TouchPhase::End), "lifting lets the page coast");
        let total = w.iter().fold(Vec2::ZERO, |sum, (d, _)| sum + *d);
        assert!((total - Vec2::new(0.0, -40.0)).length() < 0.01, "the page moves as far as the finger: {total:?}");
    }

    #[test]
    fn a_finger_held_still_becomes_a_mouse() {
        let mut r = Router::default();
        routed(&mut r, finger(TouchPhase::Start, AT), 0.0, true);
        let later = routed(&mut r, Vec::new(), LONG_PRESS + 0.01, true);
        assert_eq!(presses(&later), vec![(AT, true)], "the press goes out where the finger is");
        // From then on it drags as a mouse does, so a long press and a drag selects.
        let to = AT + Vec2::new(60.0, 0.0);
        let dragged = routed(&mut r, finger(TouchPhase::Move, to), LONG_PRESS + 0.1, true);
        assert!(wheels(&dragged).is_empty());
        assert!(dragged.contains(&Event::PointerMoved(to)));
        let up = routed(&mut r, finger(TouchPhase::End, to), LONG_PRESS + 0.2, true);
        assert_eq!(presses(&up), vec![(to, false)]);
    }

    #[test]
    fn where_fingers_do_not_pan_a_finger_is_a_mouse() {
        let mut r = Router::default();
        let mut events = finger(TouchPhase::Start, AT);
        events.extend(finger(TouchPhase::Move, AT + Vec2::new(40.0, 0.0)));
        let expected = events.clone();
        assert_eq!(routed(&mut r, events, 0.0, false), expected, "nothing changes");
    }

    #[test]
    fn a_mouse_is_left_alone() {
        let mut r = Router::default();
        let events = vec![Event::PointerMoved(AT), press_event(AT, true, Modifiers::NONE), Event::PointerMoved(AT + Vec2::new(30.0, 0.0))];
        assert_eq!(routed(&mut r, events.clone(), 0.0, true), events);
    }

    #[test]
    fn a_second_finger_hands_both_to_the_two_finger_gesture() {
        let mut r = Router::default();
        let mut all = routed(&mut r, finger(TouchPhase::Start, AT), 0.0, true);
        all.extend(routed(&mut r, contact(2, TouchPhase::Start, AT + Vec2::new(80.0, 0.0), None, false), 0.02, true));
        all.extend(routed(&mut r, finger(TouchPhase::Move, AT + Vec2::new(0.0, 30.0)), 0.04, true));
        all.extend(routed(&mut r, finger(TouchPhase::End, AT + Vec2::new(0.0, 30.0)), 0.06, true));
        all.extend(routed(&mut r, contact(2, TouchPhase::End, AT + Vec2::new(80.0, 30.0), None, false), 0.08, true));
        assert!(presses(&all).is_empty(), "neither finger clicks: {all:?}");
        assert!(wheels(&all).is_empty(), "nor pans: egui's gesture has them");
        let touches = all.iter().filter(|e| matches!(e, Event::Touch { .. })).count();
        assert_eq!(touches, 5, "every touch reaches egui, for its pinch");
    }

    #[test]
    fn a_pen_writes_and_a_palm_under_it_goes_nowhere() {
        let mut r = Router::default();
        let pen = |phase, pos| contact(9, phase, pos, Some(0.5), true);
        let mut all = routed(&mut r, pen(TouchPhase::Start, AT), 0.0, true);
        // The palm comes down while the pen writes; the window layer is following the pen.
        let palm = AT + Vec2::new(120.0, 160.0);
        all.extend(routed(&mut r, contact(3, TouchPhase::Start, palm, None, false), 0.02, true));
        all.extend(routed(&mut r, pen(TouchPhase::Move, AT + Vec2::new(20.0, 0.0)), 0.04, true));
        all.extend(routed(&mut r, contact(3, TouchPhase::Move, palm + Vec2::new(4.0, 0.0), None, false), 0.05, true));
        all.extend(routed(&mut r, pen(TouchPhase::End, AT + Vec2::new(30.0, 0.0)), 0.06, true));
        assert_eq!(presses(&all), vec![(AT, true), (AT + Vec2::new(30.0, 0.0), false)], "one stroke, the pen's");
        let palm_seen = all.iter().any(|e| matches!(e, Event::Touch { id: TouchId(3), .. }));
        assert!(!palm_seen, "the palm never reaches egui: {all:?}");
        // The palm lifts after the pen: it stays a palm to the end.
        let after = routed(&mut r, contact(3, TouchPhase::End, palm, None, false), 0.1, true);
        assert!(after.is_empty(), "{after:?}");
        assert!(!r.fingers_down());
    }

    #[test]
    fn a_palm_down_first_does_not_take_the_pen() {
        let mut r = Router::default();
        let palm = AT + Vec2::new(120.0, 160.0);
        // The palm lands first, where fingers pan; the window layer follows it.
        let mut all = routed(&mut r, finger(TouchPhase::Start, palm), 0.0, true);
        // The pen lands: the window layer sends no pointer events for it.
        let pen = |phase, pos| contact(9, phase, pos, Some(0.5), false);
        let landed = routed(&mut r, pen(TouchPhase::Start, AT), 0.02, true);
        assert_eq!(presses(&landed), vec![(AT, true)], "the pen's press is made here: {landed:?}");
        assert!(landed.iter().any(|e| matches!(e, Event::Touch { id: TouchId(1), phase: TouchPhase::Cancel, .. })), "egui forgets the palm");
        all.extend(landed);
        // The palm moves on: the window layer still moves the pointer for it, and that is dropped.
        let palm_moves = routed(&mut r, finger(TouchPhase::Move, palm + Vec2::new(30.0, 0.0)), 0.03, true);
        assert!(palm_moves.is_empty(), "{palm_moves:?}");
        let to = AT + Vec2::new(40.0, 5.0);
        let stroke = routed(&mut r, pen(TouchPhase::Move, to), 0.04, true);
        assert!(stroke.contains(&Event::PointerMoved(to)), "the pen moves the pointer: {stroke:?}");
        let lifted = routed(&mut r, pen(TouchPhase::End, to), 0.05, true);
        assert_eq!(presses(&lifted), vec![(to, false)]);
        let palm_up = routed(&mut r, finger(TouchPhase::End, palm), 0.2, true);
        assert!(presses(&palm_up).is_empty() && wheels(&palm_up).is_empty(), "{palm_up:?}");
        assert!(wheels(&all).is_empty());
    }

    #[test]
    fn a_finger_drawing_lets_go_when_the_pen_comes_down() {
        let mut r = Router::default();
        // Fingers draw here (not a panning spot): the finger is a mouse, pressed.
        let from = AT + Vec2::new(100.0, 100.0);
        routed(&mut r, finger(TouchPhase::Start, from), 0.0, false);
        let along = from + Vec2::new(10.0, 0.0);
        routed(&mut r, finger(TouchPhase::Move, along), 0.02, false);
        let landed = routed(&mut r, contact(9, TouchPhase::Start, AT, Some(0.4), false), 0.04, false);
        assert_eq!(presses(&landed), vec![(along, false), (AT, true)], "the finger's drag ends where it was, then the pen presses");
    }
}
