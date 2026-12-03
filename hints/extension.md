# extension — browser extensions

## Boss
- Say which browsers must work (Chrome, Firefox, Safari, Edge) and which manifest version the project uses.
- A new permission or host access changes what users are asked to approve and can delay store review: the user decides, so name it in your report.
- Cut by part: background (service worker), content scripts, popup or options page, with the messages between them fixed first.
- Store submission and signing are the user's steps.

## Worker
- Load the unpacked extension in a real browser and use it on real pages, including a page it should not touch.
- Ask for the narrowest permissions and host patterns that do the job.
- A background service worker is stopped and restarted at any time: keep state in storage, not in variables, and register listeners at the top level.
- A content script lives in someone else's page: do not trust its DOM, do not leak data to it, do not break its styles and survive them.
- Check messages between the parts when the receiver is not there (the tab closed, the worker asleep).
- The popup closes when it loses focus: work that must finish belongs in the background.
- No remotely loaded code; keep the content security policy strict.
- Test an update from the previous version: stored data and settings must still load.
- If the project supports several browsers, say which ones you ran.

## Reviewer
- Permissions and host access: is each one needed?
- Data taken from pages and where it goes; anything sent off the device needs a reason in the task.
- Messages from pages or other extensions are untrusted input.
- innerHTML and script injection in content scripts and extension pages.
- Listeners registered asynchronously, or state kept in memory, in a service worker.
