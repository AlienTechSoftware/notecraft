# Writing standard and template

## Template for a reference page

```markdown
# <Name>: <one-line purpose>

Status as of YYYY-MM-DD. Source: <file or module>, checked at <commit short hash>.

## Summary
What it is and what it is for, in one or two sentences.

## Remarks
Behaviour, limits, ordering, and the reasons for non-obvious choices.
Each claim: (`path/to/file.rs:123`) or (`cargo xtask <gate>`) or (test `name`).

## Parameters
| Name | Type | Unit or range | Meaning |
|---|---|---|---|

## Results and outputs
What the caller gets back, and what is written to disk.

## Errors
| Error or condition | Caller should |
|---|---|

## Example
A command or code block that runs, and its expected output.

## Not yet implemented
Anything planned but absent. Say "planned" or "proposed" here, not in the sections above.

## See also
Relative links to the related page, skill, ADR or RFC.
```

## Checklist before a document is merged

- [ ] Every claim has a source (file and line, command, or test name).
- [ ] The status line has today's date, and names the commit that was checked.
- [ ] Planned or proposed items are marked as such in the text.
- [ ] No personal data, real notebook content, or private names appear.
- [ ] Every relative link resolves (`cargo xtask docs`).
- [ ] The text follows the project's text rules (`cargo xtask text`): no curly quotes, no em dashes.
- [ ] The document is linked from its nearest index.
- [ ] If it describes a command, the command was run and its output checked.

## Style

- Short sentences. One idea per sentence.
- Present tense for what the code does today. Future tense or "proposed" for anything else.
- Name things the way the code names them (`Block::Drawing`, `ink-original.json`), so a reader can grep.
- Use tables for parameters, errors and file lists.
- Do not describe a feature from a pull request title. Check the code.

## When code and a document disagree

1. Find out which one is right, from the code and its tests.
2. If the code is right, fix the document in the same change.
3. If the document records a decision the code does not follow, open an issue or a note in the owning
   skill. Do not quietly change either one.
