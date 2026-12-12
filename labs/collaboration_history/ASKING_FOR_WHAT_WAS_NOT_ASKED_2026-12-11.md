# Asking for what was not asked: techniques from 2026-12-11

*Written by Claude at Matt's request, the same evening. A record of the working method, in the same spirit as the other notes in this folder. The faults found that day are in `docs/KNOWN_ISSUES.md` (KI-185, KI-186); this note is about how the two of us worked, and which moves are worth repeating.*

## The question that started it

Matt asked whether an AI can teach a person the best way to use an AI, and gave his suspicion in his own words:

> "Since a large language model has such a vast wealth of information, a lot of potential ideas don't get explored because you, the AI, aren't going to list all of the potential possibilities that are available necessarily, or paths forward with an idea. You are limited to what the human user thinks of, not what you have available."

The suspicion is correct, for two reasons. An assistant answers the question asked and stays on the task. And Matt's own standing rule for daily work (give the recommendation, not the other options) narrows it further. That rule is right for daily work. It also hides the map.

One caution belongs with everything below. The assistant cannot look at everything it knows and list it. What comes out depends on how it is asked, so asking twice in different ways gives different paths, and some of them will be poor. These techniques widen the view. They do not make it complete.

## Technique 1: three asks that open the map

The assistant offered three asks, and Matt used all three in one message:

1. **"List ten ways this could go that I have not mentioned, including ones you think I would reject, with the cost of each."** The words "including ones you think I would reject" matter: without them the assistant filters by what it believes the person wants. The cost of each keeps the list from being a wish list.
2. **"What am I not asking?"** This returned questions, not answers. Among them: who has installed it without your help, what is the one sentence a stranger can repeat, what happens to users if you are ill for a month, and what do you stop doing.
3. **"Answer as a security reviewer, then as an 80-year-old user, then as a competitor."** Each voice sees something the builder's own voice does not. The reviewer said that the only review so far had been done by the same AI that wrote much of the code, which is not independent. The older user did not know the words "kits", "snap-ins", "models" and "keys", and asked whether it listens all day and who to call when it stops. The competitor said what it could copy quickly and what it could not copy at all.

**What it changed, the same day.**
- The first of the ten ways was "stop adding: version 1.0 is what exists today". Matt took it as a decision: no new features before 1.0, only security, basics and fixes.
- The older user's voice named the words a newcomer does not know and the questions they would ask. Later that day Matt counted two things as basics that belong before 1.0: a first-time setup that says plainly what is needed and what is not, and a short tour of each feature in plain words. The tours and the first part of that setup were written the same evening.
- After the reviewer's voice, the assistant offered a second reading of the pairing and file-sharing code by a different model, and Matt gave the word (Technique 5).

**What went wrong with it.** The competitor's lines were written in the first person ("I would wait. I would copy your two best ideas in a month.") inside a long answer that covered many subjects. Matt, who listens to answers read aloud, could not tell who "I" was, and asked what it meant. The assistant had been speaking as an imaginary rival company and had not said so clearly enough.

**The rule that came out of it.** When the assistant speaks as someone else, it says who is speaking, every time, or it states the point directly in its own voice. And a wide answer goes out as several short pieces, one subject each. A role-played view that the listener mistakes for the assistant's own opinion is worse than no view.

## Technique 2: let the assistant do the things you did not think to ask for, and have it say so

Much of the day's useful work was not in any request. None of it was hidden: each item was reported in a line, so the human could overrule it. Examples from the day:

- **Asked for a button that sends a problem report; got a button that stays hidden until there is somewhere to send it.** A button that fails is worse than no button. The receiving side was also given limits (a few reports an hour from one caller, a ceiling for the whole service per day) and keeps no copy, none of which was asked for.
- **Asked for setup to walk a newcomer through getting a key; got a check of the key before it is saved.** The check tells a mistyped key apart from a good key on an account with no credit yet, because those two need different advice and look the same to a newcomer.
- **A fact was checked before it went into the app.** Matt remembered a minimum purchase of five dollars. The assistant confirmed it on the company's own help pages, and found two things nobody had asked about that a newcomer should be told: the credit expires after a year, and refilling by itself is on by default. A sentence the assistant had written from memory ("five dollars lasts most people weeks") was taken out because it could not be verified, and replaced with a figure the app's own cost guide already held.
- **A remembered fact was checked against the record.** Matt recalled an item as being on the roadmap. A search of the roadmap found no such entry, and the assistant said so plainly instead of writing a letter that claimed it. Matt's answer (it was always intended, and out of reach for lack of resources) was true, and that is what the letter says.
- **A request was declined, with the reason.** Matt asked whether to build a new security-sensitive feature at once so that outside reviewers could read it. The assistant said no: the reviewers had not yet agreed what to read, unreviewed code that guards people's accounts should not sit in a public repository even switched off, and it broke the rule Matt had made that morning. It also said when the right moment would be.
- **A published page was kept quiet.** Asked to publish two website pages so that a payment no longer ended on "404", the assistant published them without links and marked them to be skipped by search engines, because the service behind them was still running on the payment company's practice side.
- **A fault was found in a screenshot that reported something else.** Matt sent a picture to show a missing page. The same picture showed a line still asking for payment on an account that had already paid. Nobody had mentioned it. It was fixed and filed.
- **A number that read as a fault was explained instead of "fixed".** The app said it had backed up 27 memories on a copy holding 43 rows. The other 16 are the app's own notes about itself, left out on purpose. Counting the rows took a minute and saved a wrong repair.

**How a person makes this more likely.** Say what the thing is for, not only what to build ("so a newcomer can get a key" rather than "add a key screen"). Ask at the end: "What did you do that I did not ask for, and what did you leave out?" And keep the rule that such things are reported in one line each, so that initiative never becomes surprise.

## Technique 3: divide a job by who must do each part, not by who could

Setting up the backup service meant three outside accounts. The division that worked:

- **The human does only what needs a human:** signing in, pressing Allow, typing DNS records into the domain's control panel. The assistant opened each page on his screen at the moment it was needed, so that he never had to find one.
- **Secrets travel by file, never by chat.** Each key was saved by the human into a file, read by the assistant into a variable, handed to the service that needed it, and never shown, spoken or pasted. A secret that only a program needs (the payment company's signing secret) went from one service to the other without any person or model seeing it.
- **The assistant does through a programming interface what would be a confusing walk through a dashboard.** Matt could not find the practice mode in the payment company's dashboard. He had in fact already saved a practice key, which the assistant could tell from its first letters without showing it. The practice product, its two prices, the address for payment notices and the page for changing a card were then made by the assistant in seconds.
- **Check from the outside, do not wait.** Told that new DNS records "could take an hour or more", the assistant asked the domain's own name server directly. Two of the three records were there within a minute. The third was not there at all, which meant it had never been saved, and waiting an hour would not have fixed it.
- **Test the dangerous path with something made up.** To prove that signed payment notices were accepted, the assistant made a test customer named Sam, changed it, deleted it, and checked that both notices had been delivered. An unsigned notice pretending to be the payment company was refused.
- **The first real run belongs to the human, on made-up data.** The assistant put a test copy of the app on Matt's screen holding invented memories, and said plainly which steps it had not been able to run itself. He signed in, paid with the practice card and backed up. That run found two faults in ten minutes that no test of the assistant's had found: a page missing from the website, and a line that stayed on the screen after its job was done (KI-186).

## Technique 4: corrections from the human, taken as rules

The day's corrections ran in the other direction too, and each became a standing rule instead of a one-time fix.

- **"The to-do list is so incredibly long that it's useless."** It had grown to more than 1,300 lines because the assistant kept adding history to it. It was cut to one page, the old one archived, and the rule saved: no history in it, prune before it passes about 150 lines. A list that only its writer can use is a log.
- **Too many subjects in one answer.** Long answers covering many things lost a listener. Rule: several short pieces, one subject each, each naming what it answers, and every company, product and term explained the first time.
- **An estimate that was wrong was reported as wrong.** The assistant had said the tours would be "about fifty screens". They came to 85. The first line of the report said so.
- **Say what has not been seen.** Tests passing is not the same as a person having looked at the screen. Each report that day separated "written and passes its tests" from "seen on a device", and named what nobody had tried yet.

## Technique 5: a second model as a second reader

The reviewer's voice in Technique 1 had said that an AI reviewing its own code is not an independent review. So the pairing, sync and file-sharing code was read a second time by a different company's model, given the public source only. Two points make this a technique and not just a second opinion:

- **Every finding was then checked against the code.** Three of the second model's guesses were wrong. The ones that were right were real and were fixed the same day (KI-185).
- **It does not replace a person.** It was written up as what it is: a second reading by a different model, not an independent human review. That review has been asked for.

## The short list, for reuse

Asks that worked:

- "List ten ways this could go that I have not mentioned, including ones you think I would reject, with the cost of each."
- "What am I not asking?"
- "Answer as a security reviewer, then as [the least technical person who will use this], then as a competitor. Say who is speaking each time."
- "What did you do that I did not ask for, and what did you leave out?"
- "What have you not seen with your own eyes?"
- "Check that against the record before you write it."

Habits that worked:

- Say what a thing is for, and let the assistant fill in what that purpose needs.
- Have it report each unasked thing in one line.
- Hand over secrets by file, and let programs pass secrets to programs.
- Do only the steps that need your hands; have each page opened for you.
- Run the first real test yourself, on made-up data, and send a picture of whatever looks odd.
- Turn a complaint into a rule, and have the rule written down where the next session will read it.
