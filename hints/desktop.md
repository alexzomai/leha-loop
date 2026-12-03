# desktop — desktop GUI applications

## Boss
- Say which operating systems the change must work on; a worker can usually run only the one it is on.
- Slice by window or feature; shared settings, theming and the main menu go to one slice.
- Ask for screenshots and a plain statement of what was run, and tell the user what to try by hand.
- Packaging, signing and auto-update are release steps: the user's, unless the task is about them.

## Worker
- Run the app and use the change: a small and a large window, resizing, and a HiDPI scale or a second monitor if you can.
- Keyboard: shortcuts, tab order, Enter and Escape in dialogs, no clash with the system's own shortcuts.
- Light and dark theme, the system font size, long text and translations.
- Keep the interface responsive: long work goes off the UI thread and shows progress or can be cancelled.
- Files: paths with spaces and non-ASCII names, no permission, a file that changed or disappeared, unsaved work on quit.
- Settings and data written by the previous version must still load.
- Say in the report which systems you did not run.

## Reviewer
- Platform-specific code paths: what happens on the systems the author could not run.
- Work on the UI thread; leaked windows, timers and listeners.
- State after a crash or a forced quit: is the user's data safe?
- Privileges asked for, and files written outside the app's own folders.
- If you cannot run the app, say so instead of approving the look from the diff.
