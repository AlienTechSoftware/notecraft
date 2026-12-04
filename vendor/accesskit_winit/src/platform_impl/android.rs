// Copyright 2025 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file).

use accesskit::{ActionHandler, ActivationHandler, DeactivationHandler, TreeUpdate};
use accesskit_android::{
    InjectingAdapter,
    jni::{JavaVM, objects::JObject},
};
use winit::{
    event::WindowEvent, event_loop::ActiveEventLoop, platform::android::ActiveEventLoopExtAndroid,
    window::Window,
};

pub struct Adapter {
    // NoteCraft patch: `None` when the activity offers no view (see below).
    adapter: Option<InjectingAdapter>,
}

impl Adapter {
    pub fn new(
        event_loop: &ActiveEventLoop,
        _window: &Window,
        activation_handler: impl 'static + ActivationHandler + Send,
        action_handler: impl 'static + ActionHandler + Send,
        _deactivation_handler: impl 'static + DeactivationHandler,
    ) -> Self {
        let app = event_loop.android_app();
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.unwrap();
        let mut env = vm.get_env().unwrap();
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as *mut _) };
        // NoteCraft patch: the released crate reads GameActivity's surface view and nothing
        // else. NoteCraft's activity is a NativeActivity, which has no such field, so the view
        // also comes from the activity's own `getAccessibilityHost()` when it has one. A null
        // view means the activity wants no screen reader bridge, and the adapter does nothing.
        let view = match env.get_field(
            &activity,
            "mSurfaceView",
            "Lcom/google/androidgamesdk/GameActivity$InputEnabledSurfaceView;",
        ) {
            Ok(view) => view.l().unwrap(),
            Err(_) => {
                let _ = env.exception_clear();
                env.call_method(
                    &activity,
                    "getAccessibilityHost",
                    "()Landroid/view/View;",
                    &[],
                )
                .unwrap()
                .l()
                .unwrap()
            }
        };
        if view.is_null() {
            return Self { adapter: None };
        }
        let adapter = InjectingAdapter::new(&mut env, &view, activation_handler, action_handler);
        Self { adapter: Some(adapter) }
    }

    pub fn update_if_active(&mut self, updater: impl FnOnce() -> TreeUpdate) {
        if let Some(adapter) = self.adapter.as_mut() {
            adapter.update_if_active(updater);
        }
    }

    pub fn process_event(&mut self, _window: &Window, _event: &WindowEvent) {}
}
