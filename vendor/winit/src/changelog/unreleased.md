The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/).

The sections should follow the order `Added`, `Changed`, `Deprecated`,
`Removed`, and `Fixed`.

Platform specific changed should be added to the end of the section and grouped
by platform name. Common API additions should have `, implemented` at the end
for platforms where the API was initially implemented. See the following example
on how to add them:

```md
### Added

- Add `Window::turbo()`, implemented on X11, Wayland, and Web.
- On X11, add `Window::some_rare_api`.
- On X11, add `Window::even_more_rare_api`.
- On Wayland, add `Window::common_api`.
- On Windows, add `Window::some_rare_api`.
```

When the change requires non-trivial amount of work for users to comply
with it, the migration guide should be added below the entry, like:

```md
- Deprecate `Window` creation outside of `EventLoop::run`

  This was done to simply migration in the future. Consider the
  following code:

  // Code snippet.

  To migrate it we should do X, Y, and then Z, for example:

  // Code snippet.

```

The migration guide could reference other migration examples in the current
changelog entry.

## Unreleased

### Added

- On Wayland, implement `WindowEvent::PinchGesture` and
  `WindowEvent::RotationGesture`, delivered through the
  `zwp_pointer_gestures_v1` protocol when the compositor implements it.
- On Wayland, report pen tablets (`zwp_tablet_manager_v2`): the tip as a
  `WindowEvent::Touch` with its pressure as the force, hovering as cursor
  moves, and the barrel buttons as `WindowEvent::MouseInput` (the lower one
  `Middle`, the upper one `Right`). A touch made with the eraser end of a pen
  has bit 41 set in its `Touch::id`.

### Changed

- On Windows, a finger on a touch screen reports no force; only a pen does.
- On Windows, a touching pen that measures pressure reports a force of 0 rather
  than none when it reads 0.
