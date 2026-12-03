# cli — command-line tools

## Boss
- The interface is the contract: flags, output format and exit codes that scripts already use may not change silently. Say in the brief what must stay.
- One command or flag per slice is usually the right size; shared parsing or config loading goes first.
- Ask for the help text and the error messages in the same slice as the behaviour.
- Name the platforms that matter (Linux, macOS, Windows) if the project supports more than one.

## Worker
- Run the built program the way a user would: the normal case, every new flag, and wrong usage.
- Results go to stdout, messages and progress to stderr; check that piping the output into another program still works.
- Exit code 0 only on success; a failure says what is wrong and what to do next.
- Try it without a terminal (output to a file, input from a pipe): no colour codes, no prompt that hangs.
- Update `--help`, the README examples and shell completions together with the code.
- Paths with spaces, non-ASCII names, a missing file, a read-only folder, a very large input.
- Running the same command twice should be safe, or say clearly why it is not.
- Machine-readable output (`--json`) is a contract too: add fields, do not rename them.

## Reviewer
- Run the commands from the help text and the README as written: an example that does not work is a defect.
- Compare flags, output and exit codes with the previous behaviour: is anything a script relies on different now?
- Destructive actions need a confirmation or a dry run, and must not be the default.
- Input that reaches a shell, a path or a format string.
- Tests that run the real binary for the main case and for the failures.
