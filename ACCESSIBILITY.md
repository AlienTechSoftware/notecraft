# Accessibility

## Our commitment

NoteCraft is a note-taking app for everyone. We want people who use a keyboard,
a screen reader, or other assistive technology to be able to read, write, and
organize their notes without fighting the app.

Accessibility is part of how we build, not a separate feature. When we add a
control or a page format, we check that it can be reached and used by keyboard
and that a screen reader can make sense of it. When we find a barrier, we fix
it or we say so here.

## What we support

* **Keyboard.** Most of what NoteCraft does can be done from the keyboard. You
  can move between notebooks, sections, and pages, create and reorder pages,
  and write and format text without a mouse. The full list is in
  `docs/keyboard-shortcuts.md`. Shortcuts do not run while a text field has
  keyboard focus; that is by design, so typing is never hijacked.
* **Check Accessibility.** The Review tab has a Check Accessibility panel
  (issue #520). It scans the open page for what a screen reader or keyboard
  user would stumble on: pictures with no description, links whose words do
  not say where they go, empty headings, headings that skip a level, and
  tables with an empty header row. Each finding explains how to put it right
  and has a Go to button that takes you to the block. It re-checks as the
  page changes, and it works the same for both page formats.
* **Screen readers.** NoteCraft exposes an accessibility tree through
  AccessKit. On Android, TalkBack reads the window through it (issue #673).
  On the desktop, standard controls are exposed by the UI framework; content
  NoteCraft draws itself may not be fully exposed yet. See Known limitations.
* **Right-to-left text.** Arabic and other right-to-left scripts draw joined
  and in the right order. A page, a paragraph, or a run of text can be given
  a direction, and a line that mixes directions is laid out by the Unicode
  algorithm, so numbers stay in the right place.
* **Themes.** NoteCraft has themes (see `docs/themes.md`). If the default
  contrast does not work for you, try another theme and tell us if none of
  them does.

## Supported environments

* Windows, Linux, and macOS (desktop)
* Android (TalkBack supported through the accessibility tree)
* FreeBSD is packaged by the community; see the release notes

## Known limitations

We would rather name these than pretend they do not exist.

* **Screen reader coverage is partial on the desktop.** Standard controls are
  exposed, but some content NoteCraft draws itself, such as right-to-left
  paragraphs, may not be fully announced. This is the area we are working on.
* **Paragraph direction.** In the page editor on Windows and Linux,
  Ctrl+Shift+L sets left-to-right and Ctrl+Shift+R sets right-to-left.
  On other platforms use the direction controls on Home. See the
  [keyboard guide](docs/keyboard-shortcuts.md#writing).
* **A right-to-left page title must be clicked before you can type into it.**
  It is drawn, not typed into, until it is clicked.
* **Shortcuts pause while a text field has focus.** While you are typing in a
  text field, page-level shortcuts do not run. Use Escape or click out to
  return to page shortcuts.
* **Android hardware keyboards are untested.** Ctrl shortcuts from a hardware
  keyboard depend on the platform's modifier report and have not been tried
  on a device. The soft keyboard has been checked with Gboard for Latin text;
  CJK input methods, swipe typing, and physical phones have not been tried.

## Reporting a barrier

If you hit a barrier, please tell us. The fastest way is to open an issue on
GitHub and describe what you were trying to do, what you use (keyboard,
screen reader, platform), and what happened. You can also report it on the
NoteCraft Discord: https://discord.gg/63P7scMPyt

We treat accessibility reports like bug reports. We will confirm the barrier,
say what we can do about it, and add it to the list above until it is fixed.
