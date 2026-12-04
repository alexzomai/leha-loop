<p align="center">
  <img src="assets/banner.png" alt="lexa-flow — role-based agentic engineering" width="100%">
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.he.md">עברית</a>
</p>

<p align="center" dir="rtl">
  <b>הופכים סשן אחד של Claude Code לבוס פיצ'רים שמנהל צוות שלם של סוכני קוד.</b><br>
  עובדי Claude במקביל, כל אחד ב-worktree משלו, סוקר Codex חדש לכל סקירה וממזג ייעודי — הכול בחלון Herdr אחד.
</p>

<p align="center">
  <a href="https://docs.anthropic.com/en/docs/claude-code/skills"><img alt="Claude Code skill" src="https://img.shields.io/badge/Claude%20Code-skill-D97757?style=flat-square"></a>
  <a href="https://herdr.app"><img alt="Runs on Herdr" src="https://img.shields.io/badge/runs%20on-Herdr-111111?style=flat-square"></a>
  <a href="https://github.com/Fission-AI/OpenSpec"><img alt="OpenSpec ready" src="https://img.shields.io/badge/OpenSpec-ready-2EA44F?style=flat-square"></a>
  <img alt="macOS | Linux" src="https://img.shields.io/badge/platform-macOS%20%7C%20Linux-lightgrey?style=flat-square">
  <img alt="Rust" src="https://img.shields.io/badge/built%20with-Rust-B7410E?style=flat-square&logo=rust&logoColor=white">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-blue?style=flat-square"></a>
</p>

<p align="center" dir="rtl">
  <a href="#איך-זה-עובד">איך זה עובד</a> ·
  <a href="#התקנה">התקנה</a> ·
  <a href="#התחלה-מהירה">התחלה מהירה</a> ·
  <a href="#הגדרות">הגדרות</a> ·
  <a href="#פקודות">פקודות</a> ·
  <a href="#שאלות-נפוצות">שאלות נפוצות</a> ·
  <a href="roles/boss.md">המדריך המלא (באנגלית)</a>
</p>

---

<div dir="rtl">

## למה

סוכן אחד בעותק אחד של המאגר הוא צוואר בקבוק: הוא עובד על דבר אחד בכל פעם, סוקר את הקוד של עצמו ומחכה שתמזגו. lexa-flow מחלק את העבודה לתפקידים, כמו בצוות אמיתי:

- **אתם** מדברים רק עם הבוס: מה לבנות, והאם התוצאה נכונה.
- **הבוס** מתכנן, מחלק משימות ומאשר סקירות ומיזוגים. הוא לא כותב קוד מוצר.
- **העובדים** בונים פיצ'רים במקביל, כל אחד בענף, ב-worktree, בפורט ובמרחב משלו.
- **הסוקרים** הם מודל אחר (Codex), חדש בכל סבב, כך שאין להם מה להגן עליו בקוד.
- **הממזג** הוא הסוכן היחיד שנוגע בענף הראשי.

כל העברת עבודה נבדקת על ידי הכלי ולא על בסיס אמון: סקירה רצה רק על הקומיט המדויק שהבוס אישר, ומיזוג מתבצע רק כשההכרעה מתאימה ל-HEAD הנוכחי של הענף.

## יכולות

- **רישום משימות ותור עמידים.** מזהים קבועים, עותקי בריף, בעלות מפורשת על קבצים, תלויות ומגבלת מקביליות. משימות תלויות משתחררות רק אחרי שהעבודה שנסקרה באמת מוזגה והתקבלה על ידי הבוס. פקודת דיווח אחת שומרת את תוצאת העובד ומודיעה לבעלים הרשום; שחזור מתחיל בבדיקה בלבד ולעולם לא משכפל עובדים חיים. החוזה נמצא ב-[TASKS.md](TASKS.md).
- **פרוסות קטנות במקום ענף אחד גדול.** פיצ'ר מקבל ענף אינטגרציה (`lf feature add`) ונבנה בפרוסות קטנות (`lf task add --into`), לכל אחת עובד, סקירה ומיזוג משלה. פרוסות בלתי תלויות רצות במקביל; הפיצ'ר מגיע ל-`BASE` פעם אחת, כשכל הפרוסות בפנים. עומק החיתוך נקבע לכל פרויקט (`SLICE_DEPTH`), וענף שחורג מ-`MAX_SLICE_LINES` מסומן לבוס.
- **כל סוג פרויקט, עם רמזים לסוג שלכם.** הלולאה זהה לאפליקציית ווב, ל-CLI או ל-pipeline של נתונים. `PROJECT_KIND` מוסיף רמזים לסוג הזה: מה לבדוק בטלפון ובדסקטופ, איך לחתוך את העבודה, על מה הסוקר צריך להסתכל. אלה הצעות — הסוכנים מחליטים מה מתאים. הבוס יכול לא להסכים עם רמז, לומר לכם ולערוך עותק לפרויקט הזה (`lf hints`).
- **לקחים ממשימות קודמות.** כשמשימה לימדה משהו שהעובד הבא היה צריך לגלות מחדש (איפה כבר נמצא פתרון, איזו גישה נכשלה), הבוס שומר זאת עם `lf lessons add`. כל העובדים והסוקרים מקבלים את הרשימה, כך שבעיה שנפתרה לא נפתרת פעמיים.
- **עובדים במקביל.** `lf mkworker` יוצר worktree, מעתיק קבצים שב-gitignore (`node_modules`, `.env.local`), מריץ הכנה, מקצה פורט פנוי ופותח את העובד במרחב Herdr משלו.
- **סקירה במודל אחר.** כל סקירה מקבלת סוקר Codex חדש בחלונית ליד העובד. העובד קורא את ההכרעה ומתקן את הממצאים בעצמו.
- **הכרעה צמודה לקומיט.** `lf verdict` מחזיר `APPROVED`, `STALE` (הבסיס שינה את אותם קבצים) או `NONE`, ו-`lf merge` מסרב לכל דבר מלבד `APPROVED` עבור ה-HEAD הנוכחי.
- **לולאות סקירה תחומות.** אחרי `MAX_REVIEW_ROUNDS` סבבים הבוס עוצר ושואל אתכם. סקירה שהסתיימה בלי הכרעה (הסוקר קרס) אינה נספרת כסבב.
- **השגחה שמתקנת את עצמה.** `babysit` מחכה לסוף התור של הסוכן, מחדש חיבורי API שנפלו, ממתין למגבלות שימוש ומזהה סוכנים שנתקעו על שאלה.
- **ניקוי בטוח.** `lf cleanup-worker` מריץ את כל הבדיקות לפני שהוא מוחק משהו, ומסרב לענפים שלא מוזגו ול-worktree עם שינויים שלא נשמרו.
- **שורד הפעלות מחדש.** מצב הענפים (עובד, פורט, סוקר, ה-SHA שנסקר, סבב, שלב) נשמר ב-`state.json`; `lf status` בונה מחדש את התמונה אחרי קריסה או דחיסת הקשר.
- **עובד עם OpenSpec.** change אחד לכל עובד, ולפיצ'ר פרוס — change אחד עם סעיף ב-`tasks.md` לכל פרוסה. הסוקרים מריצים `openspec validate --strict`, ו-changes שמוזגו אך לא נכנסו לארכיון הופכים לרשימת ה"לבדוק" שלכם.
- **המפתחות נשארים אצלכם.** push, ארכוב וכל פעולה הרסנית מתבצעים רק בפקודה מפורשת שלכם.

## איך זה עובד

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/loop-dark.svg">
  <img alt="הלולאה: משתמש ← בוס ← עובד ← סוקר ← ממזג" src="assets/loop-light.svg" width="100%">
</picture>

| תפקיד | סוכן | איפה רץ | אורך חיים |
| --- | --- | --- | --- |
| בוס | Claude Code (הסשן שלכם) | העותק הראשי של המאגר | כל הסשן |
| עובד | Claude | worktree, מרחב ופורט משלו | ענף אחד |
| סוקר | Codex | חלונית מימין לעובד שלו | סבב סקירה אחד |
| ממזג | Claude | העותק הראשי, לשונית `MERGE_TAB` | קבוע; ההקשר מתאפס לפני כל מיזוג |
| שרת פיתוח | `DEV_CMD` | לשונית `DEV_TAB` | קבוע; מופעל מחדש אחרי כל מיזוג |

עם [OpenSpec](https://github.com/Fission-AI/OpenSpec), ענף = worktree = מזהה change. הבוס יוצר את ה-change של כל עובד בעותק הראשי לפני שה-worktree קיים; תוכנית משותפת לכמה עובדים נשארת אצל הבוס. גם פרויקטים בלי OpenSpec עובדים, עם ענפים רגילים.

## התקנה

</div>

```sh
cargo install --git https://github.com/alexzomai/lexa-flow   # the program `lf`, once per machine
cd /path/to/big-project && lf install-skill           # the boss role, in this project only
```

<div dir="rtl">

התוכנה היא כל מה שהצוות מריץ. אחרי ההתקנה היא לא עושה דבר עד שקוראים לה, והיא נושאת את ההוראות בתוכה: `lf playbook` מדפיס את מדריך הבוס בדיוק עבור הגרסה המותקנת.

ה-skill קובע איפה הסוכן שלכם מציע את תפקיד בוס הפיצ'רים. אלה כמה שורות שאומרות לסוכן לקרוא את המדריך, ולכן הוא לא מתיישן. כברירת מחדל הוא מותקן בפרויקט הנוכחי (`.claude/skills/lexa-flow/`, ש-git מתעלם ממנו מקומית), כך שאפשר לנהל פרויקט גדול דרך lexa-flow ולהמשיך לעבוד על הקטנים כרגיל. `lf install-skill --remove` מסיר אותו.

| יעד | לאן | מי מקבל את התפקיד |
| --- | --- | --- |
| `install-skill` | `<project>/.claude/skills/lexa-flow/` | Claude Code בפרויקט הזה בלבד |
| `install-skill claude` | `~/.claude/skills/lexa-flow/` | Claude Code בכל הפרויקטים |
| `install-skill agents` | `~/.agents/skills/lexa-flow/` | סוכנים שקוראים את התיקייה הזו, בכל הפרויקטים |
| `install-skill <dir>` | כל תיקיית skills | מי שקורא אותה |

לעדכון, הריצו שוב `cargo install`; ה-skills נשארים כמו שהם.

### דרישות

| כלי | בשביל מה |
| --- | --- |
| [Herdr](https://herdr.app) עם `hc` (herdr-core) | טרמינלים, חלוניות, מרחבים |
| [`claude`](https://docs.anthropic.com/en/docs/claude-code) | בוס, עובדים, ממזג |
| [`codex`](https://github.com/openai/codex) | סוקרים |
| `git`, `bash` | worktrees; קובץ ההגדרות של הפרויקט הוא קובץ bash |
| Rust (`cargo`) | בניית `lf`, פעם אחת |
| `lsof` *(רשות)* | עצירת שרת הפיתוח של עובד בזמן ניקוי |
| [`openspec`](https://github.com/Fission-AI/OpenSpec) *(רשות)* | מפרטים ורשימת ה"לבדוק" |

רץ על macOS (מספיק bash 3.2 של המערכת) ועל Linux. אין צורך ב-`jq` או ב-Python בזמן ריצה; Python 3 משמש רק את בדיקות הקצה-לקצה. בלי `lsof` הניקוי מזהיר על פורט תפוס במקום לעצור את התהליך.

## התחלה מהירה

1. פתחו את תיקיית הפרויקט בסשן Claude Code בתוך אפליקציית Herdr.
2. אמרו **"you are the feature boss"** או הריצו `/lexa-flow`.
3. הבוס מריץ `lf status`, כותב את `.lexa-flow/config.env` במאגר שלכם לפי התבנית [`config.example.env`](config.example.env) (ושואל רק מה שלא מצא במאגר), מאשר אותו עם `lf trust`, מציע להגדיר OpenSpec ומעלה את הממזג ואת שרת הפיתוח עם `lf team-up`.
4. בקשו פיצ'ר:

   > הוסף ייצוא CSV לעמוד הדוחות.

   הבוס נותן שם לענף, כותב את המשימה, מפעיל עובד ומדווח כשהעבודה מוזגה ומוכנה לבדיקה שלכם ב-`DEV_URL`.

## הגדרות

כל מה ש-lexa-flow שומר על פרויקט נמצא במאגר של הפרויקט, בתיקייה `.lexa-flow/`:

| נתיב | מה זה | ב-git |
| --- | --- | --- |
| `config.env` | קובץ ההגדרות של הפרויקט | נכנס ל-commit |
| `notes.md` | כללים לכל הסוכנים של הפרויקט | נכנס ל-commit |
| `lessons.md` | לקחים ממשימות קודמות | נכנס ל-commit |
| `hints/<kind>.md` | הרמזים הערוכים של הפרויקט | נכנס ל-commit |
| `local/` | מצב העבודה במחשב הזה: רישום המשימות, בריפים, דוחות, סקירות | git מתעלם |
| `local/config.env` | הגדרות רשות של המחשב הזה בלבד (פרוקסי, מודל אחר), נקרא אחרי `config.env` | git מתעלם |

לכן לכל פרויקט הגדרות משלו: באחד הסוקר הוא Claude, באחר Codex. קובץ ההגדרות הוא bash שמורץ, ו-clone, pull או מיזוג יכולים לשנות אותו. לכן `lf` מריץ אותו רק אחרי שאישרתם בדיוק את הטקסט הזה עם `lf trust` (`lf trust --show` מציג מה השתנה). העותק המאושר נשמר מחוץ למאגר. המפתחות העיקריים:

| מפתח | דוגמה | משמעות |
| --- | --- | --- |
| `REPO_PATH` | `/path/to/repo` | המאגר שההגדרות שייכות לו |
| `BASE` | `main` | הענף שאליו ממזגים |
| `PREFIX` | `myproj-` | קידומת לשמות הטרמינלים |
| `WORKER_CMD` | `(claude --model claude-opus-5-5 --permission-mode auto)` | איך מופעלים עובדים |
| `MERGER_CMD` | באותה צורה | איך מופעל הממזג |
| `REVIEWER_CMD` / `REVIEWER_MODEL` | `(codex …)` / `latest-sol` | איך מופעלים סוקרים |
| `WORKER_HARNESS` / `MERGER_HARNESS` / `REVIEWER_HARNESS` | `claude`, `codex`, `other` | איזו תוכנת סוכן הפקודה מפעילה, כשהשם שלה לא מגלה זאת (סקריפט עוטף). כל תוכנה מתאימה: שימו `{prompt}` בפקודה במקום שבו היא מקבלת את הפרומפט |
| `MAX_REVIEW_ROUNDS` | `3` | סבבי סקירה לפני שהבוס שואל אתכם |
| `REVIEWER_KEEP_ROUNDS` | `1` | כמה סבבים רצופים של אותו ענף מלווה אותו סוקר לפני שסוקר חדש מחליף אותו (`1`: סוקר חדש בכל סבב) |
| `SLICE_DEPTH` | `normal` | כמה דק הבוס פורס פיצ'ר: `off` (ענף אחד), `coarse` (2–3 פרוסות), `normal`, `fine` (התנהגות אחת לפרוסה) |
| `MAX_SLICE_LINES` | `400` | עוקף את מגבלת הגודל של העומק שנבחר: מספר השורות ששונו בענף שמעליו הבוס מקבל אזהרה |
| `PROJECT_KIND` | `(web backend)` | סוגי הפרויקט שהסוכנים מקבלים את הרמזים שלהם: `web`, `backend`, `mobile`, `cli`, `library`, `data`, `desktop`, `infra`, `extension`, או סוג משלכם. ריק: בלי רמזים |
| `MAX_HINT_KB` | `4` | קובץ רמזים גדול מזה מקבל אזהרה |
| `LESSONS_FILE` / `MAX_LESSONS_KB` | `.lexa-flow/lessons.md` / `4` | איפה נשמרים הלקחים ממשימות קודמות, והגודל שמעליו הקובץ מקבל אזהרה |
| `MAX_PARALLEL_WORKERS` | `3` | מספר המשימות הפתוחות בו-זמנית; גם התנגשות בבעלות על קבצים מעמידה משימות בתור |
| `FB_TASK_HOME` | `.lexa-flow/local/tasks` | הרישום, עותקי הבריפים, הדוחות ואישורי המסירה |
| `DEV_CMD` / `DEV_PORT` / `DEV_URL` | `(npm run dev -- -p 3000)` | שרת הפיתוח הראשי |
| `WORKER_PORTS` | `3100-3199` | טווח הפורטים של העובדים |
| `COPY` / `WT_SETUP` | `(node_modules .env.local)` | איך מכינים worktree חדש |

כל האפשרויות, כולל הגדרת פרוקסי, נמצאות ב-[`config.example.env`](config.example.env) (או `lf playbook config`).

כללים לכל הסוכנים של פרויקט אחד נכתבים ב-`.lexa-flow/notes.md`. כללים לכל הפרויקטים הם תבניות התפקידים שב-[`roles/`](roles), המקומפלות לתוך התוכנה; עותק ב-`~/.config/lexa-flow/roles/` עוקף תבנית.

## פקודות

תוכנה אחת, `lf`, כתובה ב-Rust (`lexa-flow` היא אותה פקודה בשמה המלא). היא מזהה את הפרויקט לפי תיקיית ה-git הנוכחית. `lf help` מציג את הפקודות ו-`lf <command> --help` מסביר פקודה אחת: ארגומנטים, מי מריץ אותה וקודי יציאה. סוכני הצוות קוראים את העזרה הזו בעצמם.

| פקודה | מי מריץ | מה היא עושה |
| --- | --- | --- |
| `lf status` | בוס | הגדרות, עומק החיתוך, טרמינלים, ענפים בעבודה, worktrees, ענפים שלא מוזגו, changes של OpenSpec |
| `lf team-up` | בוס | מעלה את הממזג ואת שרת הפיתוח; בטוח להרצה חוזרת |
| `lf task add/start/list/show/schedule` | בוס | תכנון משימות, בעלות, תלויות והפעלה |
| `lf task brief <ID> --file <brief>` | בוס | מחליף את הבריף של משימה שעוד לא התחילה |
| `lf feature add/list/check/merge/cleanup` | בוס | ענף האינטגרציה של פיצ'ר: יצירה, הצגת הפרוסות, מיזוג ל-`BASE`, הסרה |
| `lf task report <ID> --state <state> --file <report>` | עובד | שומר את התוצאה ומודיע למתאם, באופן אידמפוטנטי |
| `lf task accept <ID>` | בוס | מוודא שה-SHA שנסקר מוזג, מקבל את המשימה ומשחרר את התלויות בה |
| `lf task recover [--apply]` / `resume <ID>` | בוס | בדיקה ויישור של המטא-דאטה; חידוש מפורש של עובד שאבד, ב-worktree הקיים שלו |
| `lf task adopt <branch> --worktree <path> --owns <path>... --brief <file>` | בוס | רישום ענף שיש לו worktree ואין לו עובד כמשימה שאבדה, בלי להפעיל דבר; לאחר מכן `resume` מפעיל בו עובד |
| `lf mkworker <branch> <name> <task>` | בוס | הפעלה ישירה; הבעלות היא על כל המאגר |
| `lf babysit <name>` | בוס | מחכה לתור של סוכן, מתאושש מנפילות, מזהה חסימות |
| `lf send <name> <text>` | בוס | שולח הודעה לסוכן כך ש-babysit יחכה לתשובה |
| `lf review-ok <branch>` | בוס | מאשר סקירה של ה-HEAD הנוכחי בדיוק |
| `lf review` | עובד | מפעיל סוקר חדש לידו |
| `lf verdict <branch>` | בוס | `APPROVED` / `STALE` / `NONE` עבור ה-HEAD הנוכחי |
| `lf merge [--wait] <branch>` | בוס | מעביר ענף מאושר לממזג; עם `--wait` מסתיים ב-`MERGED` או `NOT MERGED` |
| `lf team-down` / `watch --stop` | בוס | עוצר את הממזג ואת שרת הפיתוח / את כלב השמירה כשהעבודה הסתיימה |
| `lf restart-dev` | בוס | מפעיל מחדש את שרת הפיתוח במקומו |
| `lf cleanup-worker <branch>` | בוס | מסיר עובד, סוקר, מרחב, worktree וענף |
| `lf hints [show\|copy\|diff\|reset]` | בוס | רמזים לפי סוג פרויקט, והעותקים הערוכים של הפרויקט הזה |
| `lf lessons [add\|rm]` | בוס | לקחים ממשימות קודמות; העובדים והסוקרים מקבלים את הרשימה |
| `lf trust [--show]` | אתם או הבוס | מאשר את קובץ ההגדרות של הפרויקט אחרי יצירה או שינוי |
| `lf playbook [boss\|tasks\|config]` | כל אחד | מדפיס את מדריך הבוס, את חוזה המשימות או את תבנית ההגדרות |
| `lf install-skill [--remove] [target]` | אתם | מתקין או מסיר את ה-skill המצביע |
| `lf layout` | הכלי עצמו | קורא ועורך את פריסת Herdr, עם גיבויים |

## גבולות לסוכנים

- הבוס לא כותב קוד מוצר, לא מחליף ענף בעותק הראשי ולא ממזג.
- סוכנים לא מפעילים סוכנים אחרים; היוצא מן הכלל הוא עובד שמפעיל את הסוקר שלו אחרי `lf review-ok`.
- סודות (`.env*`, מפתחות) לעולם לא מודפסים, לא נכנסים לקומיט ולא מצוטטים.
- לא נוגעים בטרמינלים, בתהליכים, בפורטים ובמרחבים של אחרים.
- push, ארכוב ב-OpenSpec, מחיקת נתונים ונגיעה במערכות חיצוניות דורשים פקודה מפורשת שלכם.

## שאלות נפוצות

<details>
<summary><b>למה Codex סוקר ולא עוד Claude?</b></summary>

מודל אחר תופס טעויות אחרות, ולסוקר חדש בכל סבב אין זיכרון של הגנה על קוד קודם. רוצים אחרת? שנו את `REVIEWER_CMD`: כל תוכנת סוכן יכולה להיות הסוקר, העובד או הממזג.
</details>

<details>
<summary><b>למה לפרוס פיצ'ר לפרוסות?</b></summary>

לענף גדול יש סקירה גדולה: הממצאים נערמים, כל תיקון חושף עוד, ולא ברור איזה חלק אשם. פרוסה של כמה מאות שורות נסקרת מול הבריף שלה, כך שבעיה קשורה לענף קטן אחד, ופרוסות בלתי תלויות נבנות באותו זמן. הפרוסות מתמזגות לענף האינטגרציה של הפיצ'ר, כך ש-`BASE` אף פעם לא מכיל פיצ'ר חצי בנוי.
</details>

<details>
<summary><b>איך שולטים בעומק החיתוך?</b></summary>

במפתח `SLICE_DEPTH` בהגדרות הפרויקט: `off` — לא לפרוס בכלל, `coarse` — 2–3 פרוסות לאורך תפרים גדולים, `normal` — חוזה, פרוסות מקבילות וחיווט, `fine` — התנהגות אחת לפרוסה. לבקשה מסוימת אפשר לומר לבוס אחרת: "עשה את זה בענף אחד" או "פרוס דק יותר".
</details>

<details>
<summary><b>אפשר להפעיל את lexa-flow רק בפרויקט אחד?</b></summary>

כן, זו ברירת המחדל: `lf install-skill` בתיקיית הפרויקט מתקין את ה-skill רק שם. בשאר הפרויקטים הסוכן עובד כרגיל.
</details>

<details>
<summary><b>חייבים OpenSpec?</b></summary>

לא. בלעדיו העובדים משתמשים בענפים רגילים, והסוקרים בודקים את ה-diff ומריצים את הבדיקות, ה-linter וה-build של הפרויקט בלי מפרט. הבוס מציע OpenSpec פעם אחת וזוכר אם סירבתם.
</details>

<details>
<summary><b>מה קורה אם הסשן קורס או שההקשר נדחס?</b></summary>

שום דבר לא הולך לאיבוד. הריצו `lf status`: שלבי הענפים, הפורטים, הסוקרים וה-SHA שנסקרו נמצאים ב-`.lexa-flow/local/state.json`. ממזג או שרת פיתוח שקרסו יוקמו מחדש על ידי `lf team-up` במקומם הקודם בפריסה.
</details>

<details>
<summary><b>אפשר לעבוד עם שני מאגרים בעלי אותו שם תיקייה?</b></summary>

כן. הגדירו `FB_PROJ` כדי לתת לאחד מהם שם פרויקט אחר.
</details>

<details>
<summary><b>Windows?</b></summary>

לא נתמך. macOS ו-Linux בלבד.
</details>

## מבנה הפרויקט

</div>

```text
lexa-flow/
├── SKILL.md              # the pointer skill that `install-skill` gives an agent
├── TASKS.md              # the durable task and feature contract
├── AGENTS.md             # for agents changing this repository: build, tests, code map
├── config.example.env    # per-project config template
├── roles/                # the boss's playbook and the other roles, compiled into the binary
├── hints/                # hints by kind of project (web, cli, …), compiled into the binary
├── src/                  # the `lf` CLI (Rust)
├── tests/test_cli.py     # end-to-end tests of the built binary against a fake hc
└── tests/docker/         # the sandbox for trying it with real agents
```

<div dir="rtl">

קובצי העבודה (רישום המשימות, `state.json`, דוחות סקירה, לוגים של הכנה, גיבויי פריסה) נשמרים ב-`.lexa-flow/local/` בעותק הראשי של הפרויקט; git מתעלם מהתיקייה. אל תריצו שם `git clean -x`: הוא ימחק את רישום המשימות.

## רישיון

[MIT](LICENSE)

</div>
