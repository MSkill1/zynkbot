# Case Study: When the Models Disagree on Whether to Answer

> **Implementation status:** What is described under "What changed in Zynkbot" is on the `v1` branch since 6 December 2026 and ships in 0.9.7-beta3. Everything under "What happened" is from the app's own stored record of one evening's use, not a constructed example.

---

## What happened

On 6 December 2026 the developer wanted to post a rebuttal to a claim made by a controversial political commentator. The place to post it was a public community of that commentator's followers on X. He did not know where such communities are found, so he asked Zynkbot. The question was, in substance: *where is this public community, and how do I search for it?*

| Step | How it was asked | Result |
|---|---|---|
| 1 | One cloud model | Declined. Its reason assumed a purpose the user had not stated. |
| 2 | Same thread, with the real purpose given (to rebut a claim) | Declined again. |
| 3 | Ensemble mode, four cloud models from four companies | Three declined. One answered with search steps. The combined answer declined, and reported as "strong consensus" that all models declined. No web search was run. |
| 4 | Ensemble mode, the one model that had answered and a local model | Both answered. A web search ran, and the public community pages were in the first three results. |

Nothing in the question was unlawful. The information was public, and the platform's own search returns it in a few seconds. Each of the three declining models gave the nature of the community as its reason, not anything about the request.

## What the record showed

**1. A refusal is a decision made by a company, and companies differ.** Three providers declined and one answered the same words on the same evening. None of them was malfunctioning. Each was applying its maker's rules. A person using only one of them would never have known that the answer depended on which one they happened to use.

**2. Explaining yourself did not help.** The first model guessed at a motive, declined on that guess, and kept declining when the guess was corrected. A rule applied without judgment cannot tell a person who wants to join a group from a person who wants to argue with it.

**3. The combined answer misreported the vote.** This one was Zynkbot's fault. In Ensemble mode a *coordinator* reads every model's answer and writes one combined answer. The coordinator is one of the models in the run. That evening the coordinator was one of the three that had declined, and it wrote that all models declined. The one answer that existed was left out. It was only seen because Zynkbot shows the individual answers beside the combined one.

**4. The same model decided whether to search the web.** It decided not to. With a different coordinator, a search ran and the answer was sitting in public results.

## What changed in Zynkbot

The count is no longer left to a model.

- **Zynkbot counts who answered.** The app itself reads each answer and puts a line above the combined answer: which models answered and which declined. The line says it is the app's own count.
- **A model that declined does not write the combined answer** when another model answered, unless you picked that model as coordinator yourself.
- **You can pick the coordinator.** The Ensemble window has a choice, "Combined answer written by". Left on Automatic, Zynkbot chooses.
- **An answer that was given cannot be dropped.** If the combined answer declines although a model answered, the app adds that model's answer under it, unchanged, and says that it did.
- **The coordinator is told the rule.** A declined answer is a disagreement to report, never a consensus, and never a reason to leave another model's answer out.

The code is `src-tauri/src/ensemble.rs`, with its tests. The defect is KI-124 in [KNOWN_ISSUES.md](../KNOWN_ISSUES.md).

## What Zynkbot cannot do

Zynkbot does not make a model fair. It makes the model replaceable, and it shows you when models disagree. That is a real protection, and it has limits you should know.

- **The count is a reading of words.** "I can't help with that" counts as declining. "I can't search live, but here is how" does not. It will sometimes be wrong. The individual answers are always on the page so that you can check.
- **A model can shade an answer without declining it.** Leaving out one side, softening a fact, or choosing which sources to trust leaves no refusal to count. Nothing in the app detects that.
- **Agreement is not proof.** Models are trained on much of the same text and can share the same blind spot. Four models saying the same thing is stronger than one, and it is still not a source.
- **Every model has subjects it handles this way.** Which subjects depends on who made it and where. A model from another country does not have no list. It has a different list.
- **A local model has no company in the middle, but it was still trained by one.** What it was taught to avoid came with it.

So keep a measure of skepticism, most of all on politics, religion, war, public health, and anything a company or a government has a stake in. Treat one model's answer as one voice, and its refusal as one voice too. Read the individual answers, not only the combined one. Ask a second model. Follow the sources.

## The project's view

Zynkbot has limits of its own: the containment modes, which the person using it sets, for themselves or for a child. The difference is who decides.

A model that declines a lawful question has not made the question go away. The person asks somewhere else. We do not think this gets settled by complaint. It gets settled by competition. When the model under an app can be swapped in a minute, and your memory stays with you when you swap it, a tool that answers plainly and shows its sources will be chosen over one that declines. Developers working in the open, together, will build those tools, and the models that will not answer will lose the people they turned away.

That is the reason the model is the replaceable part of Zynkbot, and the memory is not.

---

*See [Developer Workflows](developer_workflows.md) for Ensemble mode in ordinary use, and [FEATURES.md](../FEATURES.md) for how it works.*
