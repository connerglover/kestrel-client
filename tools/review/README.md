# Independent interaction reviews

Use `demo.review(role, element, revision, workspace=True)` when assigned the connected
launcher at `archive/prototypes/workspace.html`. Use the default for earlier stage screens.
The matching trace command takes `--workspace --element ELEMENT`. The two entry
pages keep their own saved selections. Keep each review on its assigned version.

This is a design prototype. Judge the experience on the assigned screen. Be critical and specific. Leave missing functionality, unimplemented backend behavior and broken technical controls out of UX ratings. Report them separately. A confusing control is a design finding, while an unimplemented click is a technical issue. If the screen cannot be assessed, mark it blocked.

## Settings task card

For Settings round 1 and follow-ups use a fresh Settings view at 1280×800 and 720×480. All roles recover from a search miss, find a launcher preference, change audio and correct a mistaken binding. Basic starts with the pointer, finds audio through search, lowers volume and checks it again after recovering the binding. Advanced changes pack order and audio, recovers the binding and checks retained choices. Reverse the pack and audio order at compact size. Expert starts with the keyboard, checks focus through search and binding recovery, sets an exact audio level, reorders packs and verifies scope and retained values. Record optional exploration separately.

## Rating a person's needs

### Comparing revisions

The lead freezes a short task card for each screen before a comparison. Keep the starting data, viewport sizes, input method and expected outcomes constant by role. Repeat the same ordinary task and the same error recovery. Record the outcome, the first wrong turn, any lost choices and the action that recovered them. Put free exploration in a separate observation. Report a concrete change to the experience before recommending an edit. If a different route, task or viewport explains a disagreement, describe that condition.

Keep the comparison in two columns. One contains repeatable facts such as actions to target, focus destination, retained values and blocked paths. The other contains individual perceptions of clarity, control and appearance. A new panel's score alone cannot establish improvement or regression. Check disputed behavior with the same inputs and record unresolved differences. A repeated subjective concern can warrant design work. Avoid revising or recruiting replacement reviewers only to move a score. A screen that misses its acceptance criteria stays in draft while other work proceeds.

For the first-launch comparison, start on Modern with fresh settings. Use Dusk, Minimal and Buttons only. Select Hidden by mistake, restore Buttons only, continue to Home and reopen Edit look. Check the four controls, focus and the next Tab destination at 1280×800 and 720×480. The lead runs `python -B tools/review/test_welcome.py` independently of the panel. Use `python -B tools/review/test_welcome.py PATH_TO_OLDER_PROTOTYPES --measure` to capture an earlier copy. This automated check has no votes. It cannot establish whether a first-time player understands the labels.

Choose only your assigned column. Compare the same task mentally with Lunar, Badlion or Feather. A score represents how well the screen satisfies this persona. Additional complexity earns nothing once this player has enough control. Describe a specific difference in your own words. Treat all reference numbers as design estimates. Never imply you tested a competitor unless you actually did. The watcher computes totals independently.

|In this order|Basic • first-time player|Advanced • regular player with several setups|Expert • power user and author|
|---|---|---|---|
|Visual design|Welcoming, recognizable and calm|Coherent and scannable without clutter|Dense where useful, precise hierarchy|
|Ease of use|Can I start unaided without knowing terms?|Can I change familiar options without a tutorial?|Can I understand the model? Routine complexity is fine.|
|Navigation|Is the next step obvious and can I get back?|Can I jump directly between related screens?|Can I reach a destination predictably, retaining context?|
|Feedback|Can I tell what I picked and what happens next?|Can I tell what changed and which setup it affects?|Can I see effective values, scope and side effects?|
|Customization|Are the defaults and a few obvious choices enough for me?|Can I tailor the important parts and reuse my setup?|Can I independently control and combine relevant parts?|
|Efficiency|Is the common path short?|Can I repeat common operations with little interruption?|Are repeated or keyboard operations economical?|
|Precision|Can I reliably choose what I mean?|Can I make a fine adjustment or an exact selection?|Is there deterministic control over the target and value?|
|Recovery|Can I reverse a mistake without fear?|Can I fix a mistake without repeating prior work?|Can I restore a specific choice without collateral changes?|
|Readability|Are labels clear and targets easy to distinguish?|Can I read the controls at compact sizes?|Is focus, contrast and legibility maintained at high density?|

### Visual design, version 4

Assess the visible work to the standard of a finished, polished desktop client, even though the underlying functionality is simulated. A working control, successful task, readable label or absence of clipping cannot establish visual excellence. Look critically at the actual imagery, styling and composition at rest and during interaction. Rate these five facets separately, in order. The tool calculates their arithmetic mean rounded to the nearest whole percent as Visual design.

1. Composition. Deliberate focal hierarchy, proportions and balance in both windows.
2. Type and spacing. Type scale, line wrapping, optical alignment, whitespace and rhythm.
3. Imagery and icons. Intentional assets that communicate specific differences. Distinguish a finished depiction from a rough placeholder. A text-only surface is judged on the appropriateness of restraint and the quality of its visual cues.
4. Visual identity. Distinct and consistent visual language across the surface, beyond attractive scenery or standard controls.
5. State polish. Hover, focus, selection, motion and active/inactive treatments remain distinct and visually coherent.

Use professional finish as a shared visual reference. A readable wireframe or placeholder-level treatment is in the 40–64 band on the affected facet, a coherent but visibly unfinished design in 65–79, and a strong polished mainstream client in 80–89. 90+ requires concrete exceptional craftsmanship beyond mainstream quality. 100 needs reference-quality detail with no identifiable improvement for this user. Identify strongest and weakest details in your first reason. No points for intended future artwork. Keep the persona lens on each facet. Never assign the same grade just because the structure fits. These bands apply per facet, never as a fixed overall ceiling.

### Evidence anchors

Use one realistic first attempt, a deliberate mistake and a more demanding second attempt. Before testing, state your goal and what you expect from it. Check a compact and a normal window. Do not score by counting implemented controls, inventing hypothetical problems, deducting for missing technical services or copying a general impression across criteria. Judge the quality of the outcome. An easy interaction can lead to an unclear choice. Rate these separately.

- Basic starts cold. Choose a setup for a specific preference without guessing what unfamiliar words mean. Reverse an accidental choice, check the result and explain the practical difference in plain language. A sufficient preset can be perfect customization. A choice made by guessing cannot.
- Advanced combines two ordinary goals in a different order. Verify that both intentions remain visible through navigation and correction. Look for lost context, ambiguous scope and avoidable repetition. An expert-only tool outside the task is irrelevant.
- Expert uses keyboard and pointer, repeats an exact action on a compact display, checks scope and verifies effective state against the preview. Familiar complexity is easy. Separate clarity of the model from precision, efficiency and error recovery.

Pick an evidence band for each criterion before choosing an integer percentage. Apply the same severity standard to the relevance of the issue for this particular persona.

|Rating|Observed fitness for this persona|
|---|---|
|100|Fully sufficient even under the relevant challenge. Name the concrete evidence. More refinement brings this player no practical benefit.|
|95–99|Exceptional on both attempts, including the stress case. Only a negligible refinement remains.|
|90–94|Excellent, with direct evidence of a clear first attempt and reliable repeat. No meaningful detour or ambiguity in this dimension.|
|80–89|Good, but a visible compromise or a correctable hesitation matters. Normal completion alone supports at most this band.|
|65–79|A goal requires guessing, backtracking or a workaround, or the challenge exposes material friction.|
|40–64|Partial. Repeated confusion or a mismatch substantially undermines the intended outcome.|
|1–39|Severe obstruction. The user can make very little progress on this need.|
|0|The design provides no usable path for a genuine need.|

For every top-band rating cite a specific observed outcome beyond the ordinary happy path. Never infer perfection from a missing complaint. If evidence is missing, test further or mark blocked. A failure that limits a core need rules out 90+ on that criterion. Do not double count a defect without distinct observed impacts. A simple screen may legitimately excel for one role and fall short for another. Keep unresolved UX concerns in the design verdict regardless of totals. No quota of complaints or high ratings.

## Reviewing a change

Before each round the lead records a short change list in `tools/review/plan.json` under `reviewChanges`. Use the key `SURFACE/ELEMENT/ROUND`. Set `from` to the last compatible round. Give each change an ID, the specific fields it could affect and three tasks. Begin each task with a short description of the change in that player's terms. Basic gets a plain player goal, Advanced gets a repeated workflow and Expert gets precise states or shortcuts. Never preselect a direction or a new percentage. Preserve each card after use so its evidence can be checked again. The welcome round 17 entry documents the prior change for comparison and does not overwrite historical scores.

1. Run `python -B tools/review/report.py ROLE html ROUND brief --element ELEMENT` before opening the draft. Replace the placeholders with the assigned values. Use `--against Feather` or `--against Badlion` to choose another benchmark on a first review. Lunar is the default. Use the same choice when submitting. The choice stays fixed for follow-ups. The brief contains your score history, last observations, test, nine prior percentages, five visual facets and current tasks. A first review without a comparable score uses the full baseline below.
2. Revisit only the changed interactions and necessary surrounding steps with the same input, settings and window sizes. Check your previous complaint. State what happened before, what happened now and why that matters for this player. If you encounter an unrelated issue, record a finding and leave its rating alone. Flag an unexpected regression for reproduction and update the allowed scope before scoring it. If hands-on evidence is missing, report blocked instead of inventing an outcome.
3. A follow-up estimate or final uses `--base PREVIOUS_ROUND`, one `--retest CHANGE_ID "Observed action and outcome"` for each tested change, and optional `--adjust CHANGE_ID FIELD NEW_PERCENT "Evidence for the difference"` for each changed percentage. Every assigned change must have a retest before a final. Unchanged results need no adjustment. The reporter inherits all other values and recomputes the visual mean and weighted score. Full replacement scorecards are rejected. Do not shift a score for a better guess, different reviewer, changed taste or an unrelated discovery.
4. On **every final**, compare one tested interaction with how you would expect it to work in your chosen client. Include `--compare-on FIELD --match comparable --comparison "Edit look reopened my saved controls in one click, as I would expect in Lunar."` Replace the example with your own evidence. Choose `stronger`, `comparable`, `weaker` or `uncertain` from Kestrel's perspective. Use uncertain and explain the gap when there is no credible equivalent. On follow-ups compare only a field you retested. The brief gives both your client's estimate and the three-client Competitor average. Both cover typical screens. Neither sets a floor, ceiling or target for this task. Visual facets share the overall visual benchmark.
5. Include `--stress "Action, expected result and actual outcome"` and `--design clear` or `--design revise`. On follow-ups add `--prior "Which previous concerns were resolved and which remain"`. A new issue can keep the design open without moving an unrelated score. Once a verdict is final, preserve it. Keep old observations and drafts local.

Fields are `composition type imagery identity states` for the visual facets and `ease navigation feedback customization efficiency precision recovery readability` for the other criteria. Use only fields listed in your brief. Compare with the previous observed result, cite the relevant rating band and explain the size of the change. A familiar route can become faster without improving first-time discoverability.

## Hands-on evidence

Use real clicks and keyboard actions in an isolated offline browser at regular and compact sizes. Try a common path, mistake and recovery. No desktop, personal data, code reading, forced actions, synthetic events, direct application state or evaluations. Record outcomes and limits. Share only observed results, never transcripts. The helper records a trace under out/ and can share a synthetic viewport with the local watcher. Never overwrite prior traces.

```python
import sys
sys.path.insert(0,'tools/review')
from demo import review, frame
with review('basic','welcome',2) as p:
    frame(p,'basic')
    # Use Playwright mouse, keyboard and accessible locators. Share frames at key changes.
```

Keep the session open for all interactions. Pass the role alone to `frame`. Save additional screenshots under unique names in out/. If a tooling failure interrupts the session, preserve the original trace. On exactly the same frozen draft, retry with `review('basic','welcome',2,attempt=2)` using your own role, element and revision. Each attempt writes a separate file. Report the failed attempt and identify the numbered trace used for the final verdict. A change to the draft requires a new revision. Preserve the same three roles and provide each role its own previous verdict.

Post via `python -B tools/review/report.py ROLE html ROUND STATE "Public note" --element ELEMENT --reaction MOOD`. Use started, testing, finding, estimate, final or blocked. At the most significant interaction and whenever a reaction changes, also send a public first-person account with state `moment`, --element and --reaction. Keep this under 320 characters. Begin with “I”. Describe the exact action, expected outcome, what appeared and why it helped or hindered this player's task. Use the visible control names. Describe the experience without internal deliberation or inferring motives. Only use a reaction you can explain with something you actually tried. A moment never changes a score, reopens a review or replaces a final verdict. Choose curious, pleased, delighted, confused, frustrated, bored, ugly, stuck or relieved. Notes up to 540 characters. Only the first compatible baseline uses a full scorecard. For that baseline, both estimate and final require `--visual` with five whole percentages in facet order and `--ratings` with **eight** whole percentages in table order starting with Ease of use. Visual design is computed, never entered twice. For a baseline final add `--stress "Action, expectation and observed result"` and `--reasons` followed by nine short quoted observations (one per criterion, ≤200 characters each) and `--design clear` only for no unresolved design issues, otherwise `--design revise`. No totals or weighting by reviewers.

## Native interaction

For native rounds use `ROLE native ROUND` in reports. The lead builds the trusted guests and the Rust `review` example. Use the isolated test display from a Python script in the repository root. Each session starts a real Studio process and a disposable profile store. Reload reopens that store. Each browser input batch goes to the shared Rust event handlers. The only pixels on the display come back from wgpu. There is no simulated editor and no live desktop window. The display renders on demand, so do not score FPS, hover timings or native window behavior. Use mouse movements to refresh transient messages. Inspect the visible results after interactions. Do not inspect files or application state.

```python
import sys
sys.path.insert(0, "tools/review")
from native import session, ready
with session("out/replace-with-assigned-trace.zip", 1320, 790) as page:
    page.screenshot(path="out/replace-with-assigned-name.png")
    # Use page.mouse, page.keyboard, page.set_viewport_size and page.reload.
    # Call ready(page) after a group of actions before each screenshot.
    # Use keyboard.type or press instead of insert_text. No DOM or evaluation.
    ready(page)
```

The native minimum window size is 720×480. The display supports sizes up to 2560×1600. Use only synthetic test content. Keep the session open as needed. Describe both successes and failures.
