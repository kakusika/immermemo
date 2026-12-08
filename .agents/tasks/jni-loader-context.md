# jni-loader-context: let the widget bridge use jni 0.22's LoaderContext

Left over from the dependency update (commit "chore(deps): update dependencies",
jni 0.21 -> 0.22). Not started; not agreed yet -- propose to the user first.

`crates/platform/src/widget.rs` (`export_recent_notes`) reaches
`dev.immermemo.app.widget.NoteWidgetProvider` by hand: activity.getClass() ->
getClassLoader() -> loadClass(name), because `Env::find_class` on a plain
native thread only sees the bootstrap loader. jni 0.22 provides this as
`LoaderContext::FromObject(activity)` (`load_class` with the dotted name):
thread context loader first, then the object's class loader, then FindClass.

Verification needs a device/emulator (`just run`): tap-to-refresh of the
home-screen widget after editing a note.
