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
//! - A finger held still for a long press and lifted where it came down opens the page's menu
//!   there, as a right click does (issue #714), unless it draws. So does a stylus held still where
//!   a pen does not draw (`pen_menu`).
//! - On the notebooks list and the page list a finger taps a row, drags to scroll, and held
//!   still and lifted in place opens the row's menu without clicking it first (issue #792).
//! - A second finger turns a held or panning finger into a two-finger gesture: egui's own pinch
//!   and two-finger scroll take it from there. So does one that comes within a long press of a
//!   lone finger that works on the ink (a line, the eraser, a shape, the lasso): that finger's
//!   press is let go and what it did is dropped (issue #901).
//! - A pen (a contact that reports a finite force) always writes. Every finger on the glass when it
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
    /// The eraser, a shape or the lasso: a mouse, which a second finger takes back as it does
    /// a line.
    Tool,
    Pan,
    PanOrClick,
    /// A list's rows (the notebooks list, the page list; issue #792): a tap clicks, a drag scrolls,
    /// and a long press lifted in place opens the row's menu without clicking the row. The press
    /// never goes out as a mouse's, so a held row is not opened under its menu.
    List,
}

impl Drag {
    fn pans(self) -> bool {
        matches!(self, Self::Pan | Self::PanOrClick | Self::List)
    }

    /// Held still, the finger stays held: a long press is only ever a menu.
    fn holds(self) -> bool {
        matches!(self, Self::Pan | Self::List)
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
    /// `still` is where a long press made it a mouse, while it has not travelled from there: lifted
    /// so, it opens the page's menu (issue #714).
    Mouse { last: Pos2, ink: Option<Ink>, still: Option<Pos2> },
}

/// A finger's press that works on the ink.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ink {
    /// Where and when the finger came down.
    start: Pos2,
    since: f64,
    /// Whether it draws a line, which keeps fingers drawing once a pen arrives.
    line: bool,
    /// Whether a finger had already drawn in this window before this one.
    inked_before: bool,
}

/// The pen on the glass.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pen {
    id: TouchId,
    /// Whether the window layer follows a finger, so the pen's pointer is made here. `None`
    /// until the events after the pen's first contact say.
    made: Option<bool>,
    /// Where and when it came down, and whether it has stayed there where it does not draw: a
    /// stylus held still and lifted opens the page's menu (issue #714).
    start: Pos2,
    since: f64,
    still: bool,
    /// Where it came down on a list row (issue #792). The router makes no press until the pen
    /// travels, so a pen held still and lifted can open the row's menu without clicking it.
    list: bool,
    /// Whether the router has pressed for the pen, once it has travelled off a list row.
    pressed: bool,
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
#[derive(Clone, Debug)]
pub struct Router {
    fingers: Vec<(TouchId, Finger)>,
    pen: Option<Pen>,
    finger_has_inked: bool,
    /// Set when a second finger takes back a press the page has seen.
    drop_stroke: bool,
    /// Where a long press asked for the page's menu this frame, sent as a right click at the end.
    menu_at: Option<Pos2>,
    /// Whether a stylus held still and lifted opens the page's menu: set by the window when a pen
    /// on the page does not draw (Select, the panning hand, Type without automatic switching), so
    /// a long press never leaves a stroke behind (issue #714).
    pub(crate) pen_menu: bool,
    /// How long a finger held still waits before it becomes a mouse, in seconds. The Android
    /// shell can change this from its right-click hold delay setting.
    long_press: f64,
}

impl Default for Router {
    fn default() -> Self {
        Self { fingers: Vec::new(), pen: None, finger_has_inked: false, drop_stroke: false, menu_at: None, pen_menu: false, long_press: LONG_PRESS }
    }
}

impl Router {
    /// Sets how long a finger held still waits before it becomes a mouse, in seconds.
    pub fn set_long_press(&mut self, seconds: f64) {
        self.long_press = if seconds.is_finite() && seconds > 0.0 { seconds } else { LONG_PRESS };
    }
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
                    // A non-finite force is no pen contact, as in the stylus reader: a driver
                    // that normalises by a zero maximum reports NaN or infinity for a finger,
                    // and counting it as a pen would palm every other finger until it lifts.
                    let pen = force.is_some_and(|f| f.is_finite()) || crate::stylus::is_eraser(id) || self.pen.is_some_and(|p| p.id == id);
                    follow = if pen {
                        tap_to_type = None;
                        let list = phase == TouchPhase::Start && matches!(target(pos).0, Drag::List);
                        self.pen_touch(event, id, phase, pos, time, list, &mut out)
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
                            if self.pen.is_some_and(|p| p.list) {
                                // On a list row the router makes the pen's press, once it travels
                                // (issue #792): the window layer's own press is dropped here.
                                if let Some(pen) = self.pen.as_mut() {
                                    pen.made = Some(true);
                                }
                                follow = Follow::Drop;
                            } else {
                                // The window layer presses for the pen: it follows the pen itself.
                                if let Some(pen) = self.pen.as_mut() {
                                    pen.made = Some(false);
                                }
                                follow = Follow::PenPass;
                                out.push(event);
                            }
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
        let long_press = self.long_press;
        for (_, finger) in &mut self.fingers {
            if let Finger::Held { start, since, press, drag, .. } = *finger
                && !drag.holds()
                && time - since >= long_press
            {
                if let Some(modifiers) = press {
                    out.push(Event::PointerMoved(start));
                    out.push(press_event(start, true, modifiers));
                }
                *finger = Finger::Mouse {
                    last: start,
                    ink: (drag == Drag::Ink && press.is_some()).then_some(Ink { start, since, line: true, inked_before: self.finger_has_inked }),
                    still: (drag != Drag::Ink).then_some(start),
                };
            }
        }
        // A long press lifted in place opens the page's menu where it came down, as a right click
        // does, after the contact's own events (issue #714).
        if let Some(at) = self.menu_at.take() {
            events_push_menu(&mut out, at);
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

    /// Whether a second finger has just taken back a press the page has seen: the window then
    /// drops what that press did. True once.
    pub(crate) fn take_dropped_stroke(&mut self) -> bool {
        std::mem::take(&mut self.drop_stroke)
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
                Finger::Held { since, drag, .. } if !drag.holds() => Some(since + self.long_press),
                _ => None,
            })
            .reduce(f64::min)
    }

    /// After a pen's first contact, once nothing of the window layer's followed it: the window
    /// layer follows a finger, so the pen's pointer is made here from now on.
    fn settle_pen(&mut self, follow: &mut Follow, out: &mut Vec<Event>) {
        if let Follow::PenStart(at) = *follow {
            let list = self.pen.is_some_and(|p| p.list);
            if let Some(pen) = self.pen.as_mut() {
                pen.made = Some(true);
            }
            if !list {
                out.push(Event::PointerMoved(at));
                out.push(press_event(at, true, Modifiers::NONE));
            }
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
        let long_press = self.long_press;
        let state = self.finger(id);
        match phase {
            TouchPhase::Start => {
                // A finger that has only just begun on the ink is half of a two-finger scroll. One
                // that has been at it longer goes on. Only a finger alone on the glass
                // counts: a later one beside it pressed nothing, and takes nothing back.
                let alone = self.fingers.iter().filter(|(_, f)| *f != Finger::Palm).count() == 1;
                let fresh = |ink: Ink| alone && time - ink.since < long_press;
                let others = self.fingers.iter().any(|(_, f)| match *f {
                    Finger::Held { .. } | Finger::Panning { .. } | Finger::Gesture => true,
                    Finger::Mouse { ink, .. } => ink.is_some_and(fresh),
                    Finger::Palm => false,
                });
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
                            Finger::Mouse { last, ink: Some(ink), .. } if fresh(*ink) => {
                                // A press made in this very call has not reached the page: what
                                // the page has in hand then is an earlier stroke, which stays.
                                self.drop_stroke |=
                                    !out.iter().any(|e| matches!(e, Event::PointerButton { button: PointerButton::Primary, pressed: true, .. }));
                                out.push(press_event(*last, false, Modifiers::NONE));
                                self.finger_has_inked = ink.inked_before;
                                *finger = Finger::Gesture;
                            }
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
                    let ink = matches!(drag, Drag::Ink | Drag::Tool).then_some(Ink {
                        start: pos,
                        since: time,
                        line: drag == Drag::Ink,
                        inked_before: self.finger_has_inked,
                    });
                    self.set(id, Finger::Mouse { last: pos, ink, still: None });
                    Follow::Pass
                }
            }
            TouchPhase::Move => match state {
                Some(Finger::Held { start, since, drag, press, .. }) if start.distance(pos) > SLOP => {
                    out.push(event);
                    if drag.pans() {
                        out.push(wheel(Vec2::ZERO, TouchPhase::Start));
                        out.push(wheel(pos - start, TouchPhase::Move));
                        self.set(id, Finger::Panning { last: pos });
                        return Follow::MovesOnly;
                    }
                    let mut ink = None;
                    if let Some(modifiers) = press {
                        out.push(Event::PointerMoved(start));
                        out.push(press_event(start, true, modifiers));
                        ink = matches!(drag, Drag::Ink | Drag::Tool).then_some(Ink {
                            start,
                            since,
                            line: drag == Drag::Ink,
                            inked_before: self.finger_has_inked,
                        });
                        self.finger_has_inked |= drag == Drag::Ink;
                    }
                    self.set(id, Finger::Mouse { last: pos, ink, still: None });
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
                Some(Finger::Mouse { ink, still, .. }) => {
                    out.push(event);
                    self.finger_has_inked |= ink.is_some_and(|ink| ink.line && ink.start.distance(pos) > SLOP);
                    let still = still.filter(|at| at.distance(pos) <= SLOP);
                    self.set(id, Finger::Mouse { last: pos, ink, still });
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
                        // Release can arrive before the frame scheduled at the hold threshold.
                        // Classify the hold here too, including where a finger only pans.
                        let long = time - since >= long_press && start.distance(pos) <= SLOP;
                        if lifted && drag != Drag::Ink && long {
                            self.menu_at = Some(start);
                            return Follow::MovesOnly;
                        }
                        let Some(modifiers) = press.filter(|_| lifted) else { return Follow::MovesOnly };
                        let short = time - since < long_press && start.distance(pos) <= SLOP;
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
                    Some(Finger::Mouse { still, .. }) => {
                        if lifted && let Some(at) = still.filter(|at| at.distance(pos) <= SLOP) {
                            self.menu_at = Some(at);
                        }
                        out.push(event);
                        Follow::Pass
                    }
                    None => {
                        out.push(event);
                        Follow::Pass
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pen_touch(&mut self, event: Event, id: TouchId, phase: TouchPhase, pos: Pos2, time: f64, list: bool, out: &mut Vec<Event>) -> Follow {
        let long_press = self.long_press;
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
                // The eraser end held still erases, and opens no page menu.
                let menu = self.pen_menu && !crate::stylus::is_eraser(id);
                self.pen = Some(Pen { id, made: None, start: pos, since: time, still: menu || list, list, pressed: false });
                out.push(event);
                Follow::PenStart(pos)
            }
            TouchPhase::Move | TouchPhase::End | TouchPhase::Cancel => {
                let made = self.pen.is_some_and(|p| p.id == id && p.made == Some(true));
                let mut list_pen = None;
                if let Some(pen) = self.pen.as_mut().filter(|p| p.id == id) {
                    pen.still &= pen.start.distance(pos) <= SLOP;
                    if phase == TouchPhase::End && pen.still && time - pen.since >= long_press {
                        self.menu_at = Some(pen.start);
                    }
                    if pen.list && made {
                        list_pen = Some((pen.start, pen.still, pen.pressed));
                    }
                }
                let menu = list_pen.is_some() && self.menu_at.is_some();
                if matches!(phase, TouchPhase::End | TouchPhase::Cancel) && self.pen.is_some_and(|p| p.id == id) {
                    self.pen = None;
                }
                out.push(event);
                if !made {
                    return Follow::Pass;
                }
                if let Some((start, still, pressed)) = list_pen {
                    // On a list row the press waits until the pen travels or lifts. A pen that lifts
                    // in place after a long press opens the row's menu and clicks nothing (#792).
                    let mut pressed = pressed;
                    if phase == TouchPhase::Move && !still && !pressed {
                        out.push(Event::PointerMoved(start));
                        out.push(press_event(start, true, Modifiers::NONE));
                        pressed = true;
                    }
                    if let Some(pen) = self.pen.as_mut().filter(|p| p.id == id) {
                        pen.pressed = pressed;
                    }
                    match phase {
                        TouchPhase::Move if pressed => out.push(Event::PointerMoved(pos)),
                        TouchPhase::Move => {}
                        _ if menu => {}
                        _ => {
                            if !pressed {
                                out.push(Event::PointerMoved(start));
                                out.push(press_event(start, true, Modifiers::NONE));
                            }
                            out.push(press_event(pos, false, Modifiers::NONE));
                            out.push(Event::PointerGone);
                        }
                    }
                    return Follow::Drop;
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

/// A right click at `at`, which opens the page's menu there.
fn events_push_menu(out: &mut Vec<Event>, at: Pos2) {
    out.push(Event::PointerMoved(at));
    for pressed in [true, false] {
        out.push(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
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

    /// A longer configured hold delay moves when the held finger becomes a mouse.
    #[test]
    fn a_custom_hold_delay_moves_the_long_press_threshold() {
        let mut r = Router::default();
        r.set_long_press(1.5);
        routed(&mut r, finger(TouchPhase::Start, AT), 0.0, true);
        assert_eq!(r.wakes_at(), Some(1.5));
        let early = routed(&mut r, Vec::new(), 1.0, true);
        assert!(presses(&early).is_empty(), "still held before the custom threshold: {early:?}");
        let later = routed(&mut r, Vec::new(), 1.51, true);
        assert_eq!(presses(&later), vec![(AT, true)], "the press goes out once the custom delay passes");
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
    fn a_nonfinite_force_is_a_finger_not_a_pen() {
        for force in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut r = Router::default();
            // The junk-force contact comes down where fingers pan; the window layer follows it.
            routed(&mut r, contact(1, TouchPhase::Start, AT, Some(force), true), 0.0, true);
            assert!(r.pen.is_none(), "force {force} is no pen contact");
            assert!(matches!(r.finger(TouchId(1)), Some(Finger::Held { .. })), "it is held as a finger: {:?}", r.fingers);
            // A second finger is not palmed under it: both go to the two-finger gesture.
            let other = AT + Vec2::new(80.0, 0.0);
            let second = routed(&mut r, contact(2, TouchPhase::Start, other, None, false), 0.02, true);
            assert!(
                second.iter().any(|e| matches!(e, Event::Touch { id: TouchId(2), phase: TouchPhase::Start, .. })),
                "the second finger reaches egui: {second:?}"
            );
            assert_eq!(r.finger(TouchId(1)), Some(Finger::Gesture));
            assert_eq!(r.finger(TouchId(2)), Some(Finger::Gesture));
        }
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

    fn secondary_clicks(events: &[Event]) -> Vec<(Pos2, bool)> {
        events
            .iter()
            .filter_map(|e| match e {
                Event::PointerButton { pos, pressed, button: PointerButton::Secondary, .. } => Some((*pos, *pressed)),
                _ => None,
            })
            .collect()
    }

    /// Issue #714: a finger held still on the page and lifted where it came down opens the page's
    /// menu there, as a right click does: after its own click, a secondary press and release.
    #[test]
    fn a_finger_long_press_lifted_in_place_opens_the_menu() {
        let mut r = Router::default();
        routed(&mut r, finger(TouchPhase::Start, AT), 0.0, true);
        routed(&mut r, Vec::new(), LONG_PRESS + 0.01, true);
        let wobble = AT + Vec2::new(2.0, 1.0);
        routed(&mut r, finger(TouchPhase::Move, wobble), LONG_PRESS + 0.05, true);
        let up = routed(&mut r, finger(TouchPhase::End, wobble), LONG_PRESS + 0.1, true);
        assert_eq!(secondary_clicks(&up), vec![(AT, true), (AT, false)], "a right click where the finger came down: {up:?}");
        let last_primary = up.iter().rposition(|e| matches!(e, Event::PointerButton { button: PointerButton::Primary, .. }));
        let first_secondary = up.iter().position(|e| matches!(e, Event::PointerButton { button: PointerButton::Secondary, .. }));
        assert!(last_primary < first_secondary, "the finger's own release comes first: {up:?}");
    }

    /// A long press that goes on to drag selects, as before, and opens no menu; a short tap and a
    /// pan open none either.
    #[test]
    fn a_long_press_drag_a_tap_or_a_pan_opens_no_menu() {
        let mut r = Router::default();
        let mut all = routed(&mut r, finger(TouchPhase::Start, AT), 0.0, true);
        all.extend(routed(&mut r, Vec::new(), LONG_PRESS + 0.01, true));
        let to = AT + Vec2::new(60.0, 0.0);
        all.extend(routed(&mut r, finger(TouchPhase::Move, to), LONG_PRESS + 0.1, true));
        all.extend(routed(&mut r, finger(TouchPhase::End, to), LONG_PRESS + 0.2, true));
        all.extend(routed(&mut r, finger(TouchPhase::Start, AT), 2.0, true));
        all.extend(routed(&mut r, finger(TouchPhase::End, AT), 2.1, true));
        all.extend(routed(&mut r, finger(TouchPhase::Start, AT), 3.0, true));
        all.extend(routed(&mut r, finger(TouchPhase::Move, AT + Vec2::new(0.0, 40.0)), 3.1, true));
        all.extend(routed(&mut r, finger(TouchPhase::End, AT + Vec2::new(0.0, 40.0)), 3.8, true));
        assert!(secondary_clicks(&all).is_empty(), "{all:?}");
    }

    /// Where a finger only pans (pen-only Draw), a long press still opens the menu, and nothing
    /// is clicked or drawn: the hold never became a press.
    #[test]
    fn a_long_press_where_fingers_only_pan_opens_the_menu_and_draws_nothing() {
        let mut r = Router::default();
        let target = |_| (Drag::Pan, false);
        let mut all = finger(TouchPhase::Start, AT);
        r.route(&mut all, 0.0, target);
        let mut later = Vec::new();
        r.route(&mut later, LONG_PRESS + 0.01, target);
        let mut up = finger(TouchPhase::End, AT);
        r.route(&mut up, LONG_PRESS + 0.2, target);
        all.extend(later);
        let primaries = all.iter().chain(up.iter()).filter(|e| matches!(e, Event::PointerButton { button: PointerButton::Primary, .. })).count();
        assert_eq!(primaries, 0, "no click reaches the page: {all:?} {up:?}");
        assert_eq!(secondary_clicks(&up), vec![(AT, true), (AT, false)]);
    }

    /// Issue #792: on a list (the notebooks list, the page list) a finger's tap clicks the row, its
    /// drag scrolls the list, and a long press lifted in place opens the row's menu without
    /// clicking the row first, which would open a page and cover the list on a phone.
    #[test]
    fn on_a_list_a_tap_clicks_a_drag_scrolls_and_a_long_press_opens_the_menu_alone() {
        let target = |_| (Drag::List, false);
        let route = |r: &mut Router, mut events: Vec<Event>, time: f64| {
            let _ = r.route(&mut events, time, target);
            events
        };
        let primaries = |events: &[Event]| events.iter().filter(|e| matches!(e, Event::PointerButton { button: PointerButton::Primary, .. })).count();

        let mut r = Router::default();
        let mut tap = route(&mut r, finger(TouchPhase::Start, AT), 0.0);
        tap.extend(route(&mut r, finger(TouchPhase::End, AT), 0.1));
        assert_eq!(presses(&tap), vec![(AT, true), (AT, false)], "a tap is a click: {tap:?}");
        assert!(secondary_clicks(&tap).is_empty());

        let mut held = route(&mut r, finger(TouchPhase::Start, AT), 1.0);
        held.extend(route(&mut r, Vec::new(), 1.0 + LONG_PRESS + 0.01));
        let wobble = AT + Vec2::new(2.0, 1.0);
        held.extend(route(&mut r, finger(TouchPhase::Move, wobble), 1.0 + LONG_PRESS + 0.05));
        let up = route(&mut r, finger(TouchPhase::End, wobble), 1.0 + LONG_PRESS + 0.1);
        assert_eq!(secondary_clicks(&up), vec![(AT, true), (AT, false)], "a right click where the finger came down: {up:?}");
        assert_eq!(primaries(&held) + primaries(&up), 0, "and no click on the row: {held:?} {up:?}");

        let mut dragged = route(&mut r, finger(TouchPhase::Start, AT), 3.0);
        dragged.extend(route(&mut r, finger(TouchPhase::Move, AT + Vec2::new(0.0, -40.0)), 3.1));
        dragged.extend(route(&mut r, finger(TouchPhase::End, AT + Vec2::new(0.0, -40.0)), 3.9));
        assert!(!wheels(&dragged).is_empty(), "a drag scrolls: {dragged:?}");
        assert_eq!(primaries(&dragged), 0, "and clicks nothing: {dragged:?}");
        assert!(secondary_clicks(&dragged).is_empty());
    }

    /// Issue #901: where fingers draw, the second finger of a two-finger scroll takes back the
    /// first one's press, and egui's gesture has both. A second finger long after leaves the
    /// stroke alone.
    #[test]
    fn a_second_finger_takes_back_a_drawing_fingers_stroke() {
        let target = |_| (Drag::Ink, false);
        let mut r = Router::default();
        let mut down = finger(TouchPhase::Start, AT);
        r.route(&mut down, 0.0, target);
        assert_eq!(presses(&down), vec![(AT, true)], "one finger draws at once");
        let along = AT + Vec2::new(0.0, 10.0);
        let mut moved = finger(TouchPhase::Move, along);
        r.route(&mut moved, 0.02, target);
        let other = AT + Vec2::new(80.0, 0.0);
        let mut second = contact(2, TouchPhase::Start, other, None, false);
        r.route(&mut second, 0.04, target);
        assert_eq!(presses(&second), vec![(along, false)], "the first finger lets go");
        assert!(r.take_dropped_stroke(), "and its stroke is dropped");
        assert!(!r.finger_has_inked(), "a scroll is not drawing");
        assert_eq!(r.finger(TouchId(1)), Some(Finger::Gesture));
        assert_eq!(r.finger(TouchId(2)), Some(Finger::Gesture));

        let mut r = Router::default();
        r.route(&mut finger(TouchPhase::Start, AT), 0.0, target);
        let mut late = contact(2, TouchPhase::Start, other, None, false);
        r.route(&mut late, LONG_PRESS + 0.1, target);
        assert!(presses(&late).is_empty() && !r.take_dropped_stroke(), "{late:?}");
        // Nor does a third contact right after it, as a resting hand lands.
        let mut third = contact(3, TouchPhase::Start, other, None, false);
        r.route(&mut third, LONG_PRESS + 0.2, target);
        assert!(presses(&third).is_empty() && !r.take_dropped_stroke(), "{third:?}");

        // One finger lifts and two come down in one frame: the page has not yet seen the first
        // lift, so what it holds is that finger's finished stroke, and nothing is dropped.
        let mut r = Router::default();
        r.route(&mut finger(TouchPhase::Start, AT), 0.0, target);
        let mut frame = finger(TouchPhase::End, AT);
        frame.extend(contact(2, TouchPhase::Start, other, None, true));
        frame.extend(contact(3, TouchPhase::Start, other, None, false));
        r.route(&mut frame, 0.1, target);
        assert_eq!(presses(&frame), vec![(AT, false), (other, true), (other, false)]);
        assert!(!r.take_dropped_stroke(), "the finished stroke stays: {frame:?}");

        // The eraser, a shape and the lasso are taken back too, and keep no finger drawing.
        let tool = |_| (Drag::Tool, false);
        let mut r = Router::default();
        r.route(&mut finger(TouchPhase::Start, AT), 0.0, tool);
        r.route(&mut finger(TouchPhase::Move, along), 0.02, tool);
        assert!(!r.finger_has_inked(), "rubbing out is not drawing");
        r.route(&mut contact(2, TouchPhase::Start, other, None, false), 0.04, tool);
        assert!(r.take_dropped_stroke());
    }

    /// A finger that draws (an ink tool for fingers) opens no menu: its press is ink.
    #[test]
    fn a_finger_long_press_with_ink_in_hand_opens_no_menu() {
        let mut r = Router::default();
        let target = |_| (Drag::Ink, false);
        let mut events = finger(TouchPhase::Start, AT);
        r.route(&mut events, 0.0, target);
        let mut up = finger(TouchPhase::End, AT);
        r.route(&mut up, LONG_PRESS + 0.2, target);
        assert!(secondary_clicks(&up).is_empty(), "{up:?}");
    }

    /// Issue #714 for a stylus: held still while a pen does not draw on the page (Select, Type without
    /// automatic switching), it opens the menu when lifted; while it draws, it writes, and opens none.
    #[test]
    fn a_stylus_long_press_opens_the_menu_only_where_it_does_not_draw() {
        let pen = |phase, pos| contact(9, phase, pos, Some(0.5), true);
        for (pen_menu, menu) in [(true, true), (false, false)] {
            let mut r = Router { pen_menu, ..Router::default() };
            let target = |_| (Drag::Pan, false);
            let mut down = pen(TouchPhase::Start, AT);
            r.route(&mut down, 0.0, target);
            let mut up = pen(TouchPhase::End, AT + Vec2::new(1.0, 1.0));
            r.route(&mut up, LONG_PRESS + 0.1, target);
            assert_eq!(!secondary_clicks(&up).is_empty(), menu, "pen menu {pen_menu}: {up:?}");
        }
        // The eraser end held still erases: it opens no menu where the tip would.
        let eraser = |phase, pos| contact(9 | crate::stylus::ERASER_TOUCH_BIT, phase, pos, Some(0.5), true);
        let mut r = Router { pen_menu: true, ..Router::default() };
        let mut down = eraser(TouchPhase::Start, AT);
        r.route(&mut down, 0.0, |_| (Drag::Pan, false));
        let mut up = eraser(TouchPhase::End, AT);
        r.route(&mut up, LONG_PRESS + 0.1, |_| (Drag::Pan, false));
        assert!(secondary_clicks(&up).is_empty(), "the eraser end: {up:?}");
        // A quick stylus tap opens none.
        let mut r = Router { pen_menu: true, ..Router::default() };
        let mut down = pen(TouchPhase::Start, AT);
        r.route(&mut down, 0.0, |_| (Drag::Pointer, false));
        let mut up = pen(TouchPhase::End, AT);
        r.route(&mut up, 0.1, |_| (Drag::Pointer, false));
        assert!(secondary_clicks(&up).is_empty(), "{up:?}");
    }
}
