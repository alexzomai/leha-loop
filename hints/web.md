# web — sites and web apps with a browser UI

## Boss
- Cut along the request path: the API or data contract first, then the screens that use it. A screen's states (loading, empty, error, no permission) belong to its slice, not to a later polish slice.
- Say in the brief which viewports matter for this change (phone, tablet, desktop) and which browsers the project supports, if it says so anywhere.
- Visual work is judged by eye: ask the worker for screenshots (paths in the report) and tell the user what to open at the dev URL and what to click.
- Shared pieces (design tokens, layout, navigation, auth) touched by two slices are a conflict waiting to happen: give them to one slice.
- Copy, translations and analytics events are easy to forget; name them in the brief when the change has them.
- A change that needs a migration or a new environment variable: say so in your report, the user deploys.

## Worker
- Look at the result in a real browser, not only in tests: a phone width (about 375 px), a tablet width and a desktop width. Take screenshots at the widths that matter.
- At the phone width check touch: targets big enough to tap, nothing that works only on hover, the on-screen keyboard not covering the field being typed in.
- Walk every state of what you changed: loading, empty, error, long text, many items, no permission, slow network.
- Use it with the keyboard only (tab order, visible focus, Escape closes); inputs need labels, images need alt text.
- Reload the page, use Back, and open the URL directly in a new tab: the state should survive or fail cleanly.
- Keep the browser console free of errors and warnings you introduced; watch the network tab for requests repeated on every render.
- If the project supports Safari or iOS, say in the report whether you could check there: many layout and date bugs live only there.
- Validate on the server too; the check in the browser is for comfort, not for safety.

## Reviewer
- When the change touches what a user sees, run the app and open the changed screens in a browser at a phone width and a desktop width: a diff does not show overflow or overlap. If you cannot, say so first in `Coverage`.
- User text rendered as HTML, URLs built from input, tokens in localStorage or in the URL: look for XSS and leaks.
- Access rules must hold on the server: try the request without the guard the UI adds.
- Missing states (loading, empty, error) and a broken keyboard path are defects when the task touches that screen.
- New dependencies: their size, and whether the project already has something for the job.
- Secrets and server-only configuration must not reach the client bundle.
