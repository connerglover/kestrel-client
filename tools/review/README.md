# Strict hands-on procedure

## GUI walkthrough reviews

The walkthrough is an interactive design prototype. Evaluate **only** the GUI and experience of finding, understanding, adjusting and reversing its controls. Ignore missing game, network, filesystem, authentication, persistence or other implementation behavior. No requirement for real feature execution or reload persistence below applies to these rounds. Try realistic clicks and keyboard input. Review the clarity of simulations and transitions. Separate technical failures such as a broken button from a design concern such as an ambiguous label. Log technical issues and feature requests separately without deducting for technical completeness. If you cannot see the screen, mark blocked. Never invent a rating.

Score each assigned element independently. Use the public report API below. Always supply --element ELEMENT. For finals, add --design clear when there are no design complaints, or --design revise and state each unresolved design concern. Optionally add --reaction curious, pleased, delighted, confused, frustrated, bored, ugly, stuck or relieved based on your own assessment. Describe the observed action concisely. No model transcripts. For a local live viewport use demo.frame(page,role) only on the isolated preview during an active review. No desktop, accounts or personal content. Use actual clicks and keyboard events in the isolated browser. Example:

```python
import sys
sys.path.insert(0,'tools/review')
from demo import review, frame
with review('basic','title',1) as p:
    frame(p,'basic')
    # operate with p.get_by_role, keyboard, mouse etc. Call frame after material changes.
```

## Procedure

Starting with review round 7, give each reviewer a fresh context and the same frozen build, role, maximum points, scoring anchors and task outcomes. Withhold earlier scores, reference scores, the passing threshold, implementation details, code and other reviewers' feedback until verdicts are final. Reassess the entire surface on every iteration. A successful fix earns credit only for its demonstrated effect.

- Use a new isolated browser context for each reviewer. Open the actual local file offline. Keep the desktop pointer untouched. Use pointer drags, ordinary clicks, keyboard input, focus traversal, real save, resize and reload. Use only rendered UI and accessible controls. Avoid forced clicks, injecting events or state, inspecting source or using hidden controls. Screenshots support visual findings only.
- Record a local Playwright trace including snapshots, screenshots and actions, excluding sources. Use synthetic data in disposable contexts. Keep traces under ignored `out/` and off the dashboard. For native interfaces require actual interaction with the running application in an isolated test environment. A controller test or framebuffer capture alone cannot qualify.
- Attempt a realistic end-to-end task for the assigned persona. Include a mistake, recovery, a compact window, and persistence across reload. Deliberately try to disprove useful claims. Record at least five reproducible actions, expectations and observations. Include the first failed step, impact, any workaround, and limits of coverage. Keep public notes free of personal data. Mark untested behavior explicitly. If interaction is unavailable, report blocked.
- Score each weighted category to one decimal place. Zero means absent in the tested workflow. Half means partial or unreliable. 70% means core tasks work with material friction. 85% means solid with noticeable compromises. 95% requires exceptional polish under stress. Full credit requires no meaningful defect after difficult tests. Give reasons for each category. Avoid double counting one failure unless it has two distinct consequences.
- The lead checks all three traces and results against the reviewed build before accepting a verdict. Keep the original verdicts even when reviewers disagree. Never coach towards a pass. For a stricter reassessment of an unchanged build, use a fresh round number and explicitly identify the frozen build in the report.

- GUI evaluates visual hierarchy, typography, contrast, state feedback, layout across sizes and consistency.
- Ease evaluates first use, discoverability, how few steps common tasks need, clarity, mistakes and recovery. Use the persona's normal tasks.
- Customization evaluates the range, precision and persistence of placement, appearance, visibility and profiles. Test effective results after resizing and reloading.
- Power evaluates expert workflows such as synchronized KSS, syntax recovery, keyboard control, shortcuts and reversible grouped edits. It carries zero weight for Basic.


Post concise updates with `python -B tools/review/report.py ROLE html ROUND started "Public note"`. Use testing, finding, estimate and final as the review proceeds. Only estimates and finals include `--points GUI EASE CUSTOMIZATION POWER`. Use the maximums supplied for your persona in your assignment. Each note can contain up to 540 characters.

For leads only, dashboard details and aggregation are in the development ledger. Reviewers should open only this procedure and the product under test.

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
