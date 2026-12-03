# mobile — iOS, Android and cross-platform apps

## Boss
- Say in the brief which platforms and minimum OS versions the change must work on; for a cross-platform app, whether both must be checked.
- Slice by screen or flow; shared navigation, theming and storage go to one slice.
- A worker has a simulator or an emulator at best. Ask it to state plainly what it ran and what nobody has seen on a real device, and tell the user what to check by hand.
- Store release, signing and review are the user's steps. A change that needs a new permission or a privacy declaration: tell the user.
- Backend changes the app depends on ship first and stay compatible with the app versions already installed.

## Worker
- Run it on a simulator or emulator if the machine has one: a small phone and a large one, portrait and, if the app allows it, landscape.
- Check safe areas (notch, home indicator, status bar), dark mode, and the largest system font size.
- The on-screen keyboard must not cover the field or the submit button.
- Walk the unhappy paths: no network, slow network, permission denied, the app sent to the background and brought back mid-flow, a cold start from a deep link or a notification.
- Old app versions keep talking to the same server: do not change what they depend on.
- Keep work off the main thread; a list with many items should still scroll.
- Say in the report what you could not run: a real device, the other platform, push, payments.

## Reviewer
- Lifecycle and state: what happens on rotation, backgrounding, process death and return.
- Permissions asked at the moment of need, with a working path when refused.
- Secrets and tokens in secure storage, not in plain preferences or logs.
- Platform parity when the code is shared: a fix on one side may break the other.
- Accessibility labels on new controls; text that survives large fonts and long translations.
- If you cannot run the app, say so in the report instead of approving the look from the diff.
