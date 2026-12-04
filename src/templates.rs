//! Video formats a channel makes again and again, as templates: the frame,
//! the length, the energy, the music and captions, and the beats in order
//! with what each must do. `start_from_template` lays one onto a fresh
//! project in one undo step — the narration section by section, a chapter
//! per beat, captions and music — and answers with the storyboard, so every
//! episode starts from the same structure and only the story changes.

use crate::edits::{Document, EditError, EditOp};
use crate::json::Value;

struct Beat {
    id: &'static str,
    /// May several sections in a row be this beat (steps, chapters)?
    repeats: bool,
    /// What the beat must do on screen.
    rule: &'static str,
    /// concept: draw the idea itself (diagram, parts, data); real: a photo,
    /// footage or a screenshot of the actual thing; type: words alone;
    /// brand: the channel's own marks.
    visual: &'static str,
    /// The cut into this beat, chosen from what the change means.
    enter: &'static str,
}

/// Where a Short's captions sit: above what the YouTube Shorts player lays
/// over the bottom of the picture (the channel row starts at about y 1433 of
/// 1920, measured on an iPhone screenshot of a live Short on 4 Dec 2026) and
/// clear of the button column on the right (the spoken word grows 10 %, so the
/// box stays short of x 870); a phone also crops about 4 % off each side.
/// At 0.645 three caption lines end near y 1330, about 100 px above the channel row.
const SHORTS_CAPTION_Y: f64 = 0.645;
const SHORTS_CAPTION_WIDTH: f64 = 0.58;

struct Template {
    id: &'static str,
    what: &'static str,
    format: &'static str,
    length: &'static str,
    energy: &'static str,
    /// How long one scene holds at this energy.
    scene: &'static str,
    music: &'static str,
    music_gain: f64,
    /// Captions drawn into the picture (size, height in the frame), or None:
    /// a long video's viewers switch YouTube's captions on, fed an exact SRT
    /// from export_subtitles, and its designed scenes stay uncluttered.
    burned_captions: Option<(i64, f64, f64)>,
    beats: &'static [Beat],
    /// A free structure: the sections are named and ordered by the story itself (no fixed beats); the first is
    /// the opening and the last the ending. A channel that must not look templated tells each story its own way
    /// (Halil, 4 Dec 2026: "tamamen herşey özgün olmalı o videoya").
    free: bool,
}

/// The roles a free structure's sections take by position.
const FREE_OPENING: Beat = Beat { id: "opening", repeats: false, rule: "the opening: what changes in the viewer's own life, said and shown in under 2 s; the first frame reads like a thumbnail with the sound off", visual: "real", enter: "open on a moving image, no fade-in or logo" };
const FREE_MIDDLE: Beat = Beat { id: "part", repeats: true, rule: "one piece of information; the picture changes when the information changes, never on a timer", visual: "concept", enter: "chosen from what the change means" };
const FREE_ENDING: Beat = Beat { id: "ending", repeats: false, rule: "an ending chosen for this story: a seamless loop back to the opening, a question the viewer can really answer, or the next step", visual: "concept", enter: "chosen from what the ending does" };

const TEMPLATES: &[Template] = &[
    Template {
        id: "explainer-short",
        what: "a vertical short that explains one idea: how something works",
        format: "9:16",
        length: "45-75 s",
        energy: "punchy",
        scene: "1.5-3 s per scene, one idea each",
        music: "drive",
        music_gain: -7.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "0-3 s: a question or a surprising claim, never the logo; the key word on screen within 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "setup", repeats: false, rule: "what we are talking about, in one plain sentence", visual: "concept", enter: "push: the explanation starts" },
            Beat { id: "mechanism", repeats: true, rule: "how it works, one step per section, at most five words per line on screen; draw the idea, not decoration", visual: "concept", enter: "hard cut on the beat between steps; a change of colour marks a new step" },
            Beat { id: "example", repeats: false, rule: "one concrete case the viewer knows from daily life", visual: "real", enter: "zoom in: into a case" },
            Beat { id: "proof", repeats: false, rule: "a number or a contrast, held at least 1.5 s; name its source or mark it illustrative", visual: "concept", enter: "hard cut or a flash: contrast" },
            Beat { id: "recap", repeats: false, rule: "the one sentence to remember", visual: "type", enter: "dip to the backdrop colour: a breath" },
            Beat { id: "cta", repeats: false, rule: "one action (the next episode, follow), held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "news-short",
        what: "a vertical short on today's news: what happened and why it matters",
        format: "9:16",
        length: "30-50 s",
        energy: "hyper",
        scene: "1-2 s per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the headline as a claim in under 2 s", visual: "real", enter: "open on the news itself, no fade-in" },
            Beat { id: "what", repeats: false, rule: "who, what, when, with the real source on screen (a screenshot of the announcement or article)", visual: "real", enter: "hard cut" },
            Beat { id: "why", repeats: false, rule: "why it matters to the viewer, in their terms", visual: "concept", enter: "push: from the fact to its meaning" },
            Beat { id: "proof", repeats: false, rule: "a number or a quote with its source on screen, held at least 1.5 s", visual: "concept", enter: "hard cut or a flash" },
            Beat { id: "next", repeats: false, rule: "what happens next, or what the viewer can do", visual: "real", enter: "slide: moving on" },
            Beat { id: "cta", repeats: false, rule: "one action, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "deep-dive",
        what: "a long landscape video that takes one subject apart, chapter by chapter",
        format: "16:9",
        length: "8-15 min",
        energy: "calm",
        scene: "4-10 s per scene; a new look every chapter",
        music: "calm",
        music_gain: -12.0,
        burned_captions: None,
        beats: &[
            Beat { id: "hook", repeats: false, rule: "a cold open: the most striking moment of the story in 20-40 s, before any title", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "promise", repeats: false, rule: "what the viewer will understand by the end, in one sentence, with the video's title", visual: "type", enter: "dip to the backdrop colour, then the title" },
            Beat { id: "chapter", repeats: true, rule: "one question per chapter: the question on screen, the explanation, an example; 1-3 min each, each in its own visual style", visual: "concept", enter: "a chapter card with the chapter's question" },
            Beat { id: "synthesis", repeats: false, rule: "how the chapters connect: one picture that holds them all", visual: "concept", enter: "zoom out: to the big picture" },
            Beat { id: "takeaways", repeats: false, rule: "three points to keep, each held long enough to read twice", visual: "type", enter: "hard cut" },
            Beat { id: "cta", repeats: false, rule: "the next video or subscribe, held at least 3 s; the brand belongs here", visual: "brand", enter: "hard cut" },
        ],
        free: false,
    },
    Template {
        id: "myth-short",
        what: "a vertical short that checks a belief people repeat: myth or fact, with the evidence",
        format: "9:16",
        length: "30-50 s",
        energy: "punchy",
        scene: "1.5-3 s per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the belief itself as people say it, in quotes, in under 2 s; the viewer's own object on screen", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "belief", repeats: false, rule: "why people believe it: where it comes from, in one plain sentence", visual: "concept", enter: "push: into the reason" },
            Beat { id: "evidence", repeats: true, rule: "the test or the source that settles it, one piece per section, the source named on screen", visual: "concept", enter: "hard cut on the beat" },
            Beat { id: "verdict", repeats: false, rule: "one stamp on screen, MYTH or FACT (or PARTLY), held at least 1.5 s, while the narration says the result as a natural sentence; never a label word such as Verdict on screen or in speech", visual: "type", enter: "a flash: the verdict" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "facts-short",
        what: "a vertical short of a few quick facts on one subject, one fact every 5-7 s",
        format: "9:16",
        length: "25-40 s",
        energy: "hyper",
        scene: "one fact per scene, 5-7 s",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the subject and the promise (how many facts) in under 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "fact", repeats: true, rule: "one fact that stands alone, its number or contrast big on screen; a counter shows which fact this is", visual: "concept", enter: "hard cut on the beat; the counter advances" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "countdown-short",
        what: "a vertical short that lists a few items numbered from 1, the strongest last",
        format: "9:16",
        length: "35-55 s",
        energy: "punchy",
        scene: "one item per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "what is at stake for the viewer and how many items, in under 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "item", repeats: true, rule: "one item: its number big, counting up from 1 (never down from 3: viewers told \"3 things\" expect 1 first), its name, one sentence why; the strongest item comes last", visual: "concept", enter: "hard cut on the beat; the number changes first" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "mistake-short",
        what: "a vertical short that shows a common mistake and the right way",
        format: "9:16",
        length: "30-50 s",
        energy: "punchy",
        scene: "1.5-3 s per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the mistake the viewer is making, in their words, in under 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "mistake", repeats: false, rule: "the mistake shown plainly, crossed out or marked red", visual: "concept", enter: "hard cut" },
            Beat { id: "fix", repeats: true, rule: "the right way, one step per section, marked green", visual: "concept", enter: "push: from wrong to right" },
            Beat { id: "why", repeats: false, rule: "why the right way protects the viewer, one sentence with a number if there is one", visual: "concept", enter: "hard cut or a flash" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "steps-short",
        what: "a vertical short that walks through a task step by step on the real screen",
        format: "9:16",
        length: "25-50 s",
        energy: "punchy",
        scene: "one step per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the problem the steps solve, in under 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "step", repeats: true, rule: "one step: a real screenshot of the app or help page inside a drawn phone frame, the tap marked, the step's number and label big", visual: "real", enter: "hard cut on the beat; the number advances" },
            Beat { id: "result", repeats: false, rule: "what the viewer has once done, shown on the same screen", visual: "real", enter: "push: the result" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "before-after-short",
        what: "a vertical short that shows a measured change: the result first, then how",
        format: "9:16",
        length: "30-50 s",
        energy: "punchy",
        scene: "1.5-3 s per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the after, with its number, in under 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "before", repeats: false, rule: "the starting state with its own number, side by side with the after", visual: "concept", enter: "wipe: back to the start" },
            Beat { id: "how", repeats: true, rule: "what changed it, one step per section", visual: "concept", enter: "hard cut on the beat" },
            Beat { id: "difference", repeats: false, rule: "before and after side by side, the change as one big number", visual: "concept", enter: "a flash: the difference" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "versus-short",
        what: "a vertical short that compares two options on the same points and says who should pick which",
        format: "9:16",
        length: "35-55 s",
        energy: "punchy",
        scene: "1.5-3 s per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the choice the viewer faces, both names on screen, in under 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "first", repeats: false, rule: "the first option on its own, its colour and side of the screen kept to the end", visual: "concept", enter: "slide in from its side" },
            Beat { id: "second", repeats: false, rule: "the second option, on the other side in its own colour", visual: "concept", enter: "slide in from its side" },
            Beat { id: "point", repeats: true, rule: "one point of comparison per section, both options' answers side by side", visual: "concept", enter: "hard cut on the beat" },
            Beat { id: "pick", repeats: false, rule: "who should pick which, in one sentence each; no winner for everyone", visual: "type", enter: "a flash: the verdict" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "reply-short",
        what: "a vertical short that answers one viewer's question from the comments",
        format: "9:16",
        length: "25-45 s",
        energy: "punchy",
        scene: "1.5-3 s per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the viewer's comment on screen as a drawn comment card (name shortened), read out, in under 2 s", visual: "type", enter: "open on a moving image, no fade-in" },
            Beat { id: "answer", repeats: true, rule: "the answer, one point per section, at most three", visual: "concept", enter: "hard cut on the beat" },
            Beat { id: "cta", repeats: false, rule: "ask for the next question in the comments, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "thread-short",
        what: "a vertical short told as an exchange of messages, then the lesson",
        format: "9:16",
        length: "30-50 s",
        energy: "punchy",
        scene: "one message per beat",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the first message as a drawn chat bubble (the channel's own drawing, never an app's interface), in under 2 s", visual: "concept", enter: "open on a moving image, no fade-in" },
            Beat { id: "message", repeats: true, rule: "one message per section, alternating sides; the pause between messages is the tension", visual: "concept", enter: "each bubble pops in on its first word" },
            Beat { id: "turn", repeats: false, rule: "the message that gives it away, marked", visual: "concept", enter: "a flash: the tell" },
            Beat { id: "lesson", repeats: false, rule: "what to do when this message comes, one sentence", visual: "type", enter: "hard cut" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "pov-short",
        what: "a vertical short that puts the viewer inside a moment, then shows what to do",
        format: "9:16",
        length: "30-50 s",
        energy: "punchy",
        scene: "1.5-3 s per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "POV on screen and the moment: place, time, problem, in under 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "detail", repeats: false, rule: "one concrete detail that makes the moment real", visual: "real", enter: "push: closer" },
            Beat { id: "problem", repeats: false, rule: "what goes wrong if nothing is done", visual: "concept", enter: "hard cut" },
            Beat { id: "choice", repeats: true, rule: "what the viewer should do, one step per section", visual: "concept", enter: "hard cut on the beat" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "series-short",
        what: "a vertical short that is one numbered episode of a series, one subject per episode",
        format: "9:16",
        length: "40-60 s",
        energy: "punchy",
        scene: "1.5-3 s per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the series mark with the episode number and this episode's question, in under 2 s", visual: "brand", enter: "open on a moving image, no fade-in" },
            Beat { id: "setup", repeats: false, rule: "what we are talking about, in one plain sentence", visual: "concept", enter: "push: the explanation starts" },
            Beat { id: "mechanism", repeats: true, rule: "how it works, one step per section", visual: "concept", enter: "hard cut on the beat" },
            Beat { id: "example", repeats: false, rule: "one case from daily life", visual: "real", enter: "zoom in: into a case" },
            Beat { id: "next", repeats: false, rule: "the next episode's subject on screen", visual: "type", enter: "dip to the backdrop colour" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "teaser-short",
        what: "a vertical short that opens a question and sends the viewer to the long video for the answer",
        format: "9:16",
        length: "30-50 s",
        energy: "punchy",
        scene: "1.5-3 s per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the most striking moment of the long video, in under 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "setup", repeats: false, rule: "the question the long video answers", visual: "concept", enter: "push" },
            Beat { id: "tease", repeats: true, rule: "what the long video shows, without the answer", visual: "concept", enter: "hard cut on the beat" },
            Beat { id: "cta", repeats: false, rule: "the long video's title and a pointer to the related video link, held at least 3 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "story-short",
        what: "a vertical short that tells one real, sourced event: the peak first, then how it happened",
        format: "9:16",
        length: "35-55 s",
        energy: "punchy",
        scene: "1.5-3 s per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the peak of the event (the loss, the number), in under 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "rewind", repeats: false, rule: "back to how it started, with the date and the source on screen", visual: "real", enter: "wipe: back in time" },
            Beat { id: "tension", repeats: true, rule: "how it unfolded, one turn per section", visual: "concept", enter: "hard cut on the beat" },
            Beat { id: "resolution", repeats: false, rule: "how it ended and what is known for sure", visual: "concept", enter: "a flash" },
            Beat { id: "lesson", repeats: false, rule: "what the viewer can do so it does not happen to them", visual: "type", enter: "hard cut" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "claim-short",
        what: "a vertical short on someone's claim or prediction: who says it, why, and the other side",
        format: "9:16",
        length: "35-55 s",
        energy: "punchy",
        scene: "1.5-3 s per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the claim with whose claim it is, both on screen, in under 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "reasons", repeats: true, rule: "the reasons given for it, one per section, still attributed", visual: "concept", enter: "hard cut on the beat" },
            Beat { id: "counter", repeats: false, rule: "the other side or the caveat, with its source", visual: "concept", enter: "a flash: the other side" },
            Beat { id: "known", repeats: false, rule: "what is actually known today, one plain sentence", visual: "type", enter: "hard cut" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "quiz-short",
        what: "a vertical short that asks the viewer to guess before the answer: which one is AI, which one is real",
        format: "9:16",
        length: "30-50 s",
        energy: "punchy",
        scene: "one round per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the challenge in under 2 s: can you tell which one is AI", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "round", repeats: true, rule: "one round: the two choices side by side, labelled A and B, a visible 3-second countdown, then the answer marked on the choice as an icon badge in its corner (an AI mark on red, a camera on green) and the frame colour, never words over a face", visual: "real", enter: "hard cut on the beat; the answer lands on the beat" },
            Beat { id: "tell", repeats: false, rule: "how to tell next time: the one sign that gave it away, pointed at on the picture", visual: "concept", enter: "zoom in: onto the sign" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "test-short",
        what: "a vertical short that runs a real test and shows the measured result",
        format: "9:16",
        length: "35-55 s",
        energy: "punchy",
        scene: "1.5-3 s per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "what was tested and the surprising result, in under 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "setup", repeats: false, rule: "the test: what was asked or done, the same for every subject, shown plainly", visual: "concept", enter: "push: the test starts" },
            Beat { id: "trial", repeats: true, rule: "one subject's real result per section: a real screenshot or recording of its answer, the key part marked", visual: "real", enter: "hard cut on the beat" },
            Beat { id: "result", repeats: false, rule: "the results side by side, the measure as one big number or mark each", visual: "concept", enter: "a flash: the result" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "recap-short",
        what: "a vertical short that sums up the week's stories, one story every 8-12 s",
        format: "9:16",
        length: "40-60 s",
        energy: "punchy",
        scene: "one story per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "the week in one line and how many stories, in under 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "story", repeats: true, rule: "one story: its picture, one sentence of what happened and one of what it means for the viewer; a counter shows which story this is", visual: "real", enter: "hard cut on the beat; the counter advances" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "timeline-short",
        what: "a vertical short that tells how something came to be, in a few dated steps",
        format: "9:16",
        length: "40-60 s",
        energy: "punchy",
        scene: "one date per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "where things stand today and the question of how we got here, in under 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "milestone", repeats: true, rule: "one dated step: the year big, one sentence, its picture; a line along the screen shows how far the story has come", visual: "concept", enter: "slide along the timeline" },
            Beat { id: "today", repeats: false, rule: "back to today: what it means for the viewer now", visual: "real", enter: "zoom out: to today" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "followup-short",
        what: "a vertical short that follows up a story already told: what was said, what changed, what comes next",
        format: "9:16",
        length: "30-50 s",
        energy: "punchy",
        scene: "1.5-3 s per scene",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[
            Beat { id: "hook", repeats: false, rule: "what changed since, in the viewer's terms, in under 2 s", visual: "real", enter: "open on a moving image, no fade-in" },
            Beat { id: "before", repeats: false, rule: "what was known last time, with its date, briefly", visual: "concept", enter: "wipe: back to then" },
            Beat { id: "change", repeats: true, rule: "what is new, one fact per section, with its source on screen", visual: "real", enter: "hard cut on the beat" },
            Beat { id: "next", repeats: false, rule: "what happens next or what the viewer can do now", visual: "concept", enter: "push" },
            Beat { id: "cta", repeats: false, rule: "one short question the viewer can answer from their own life, held at least 2 s; the brand belongs here", visual: "brand", enter: "hard cut on the beat" },
        ],
        free: false,
    },
    Template {
        id: "short-free",
        what: "a vertical short told in the structure its own story needs: sections named and ordered by the writer",
        format: "9:16",
        length: "30-60 s",
        energy: "set by the story",
        scene: "the picture changes when the information changes",
        music: "drive",
        music_gain: -8.0,
        burned_captions: Some((60, SHORTS_CAPTION_Y, SHORTS_CAPTION_WIDTH)),
        beats: &[],
        free: true,
    },
];

fn bad(path: &str, message: impl Into<String>) -> EditError {
    EditError::Validation { path: path.into(), message: message.into() }
}

fn describe(t: &Template) -> Value {
    let mut o = Value::obj();
    o.set("template", Value::str(t.id));
    o.set("what", Value::str(t.what));
    o.set("format", Value::str(t.format));
    o.set("length", Value::str(t.length));
    o.set("energy", Value::str(t.energy));
    o.set("scene", Value::str(t.scene));
    o.set("captions", Value::str(if t.burned_captions.is_some() { "burned into the picture" } else { "none in the picture: export_subtitles {format: srt} for the platform's captions" }));
    o.set(
        "beats",
        Value::Array(
            t.beats
                .iter()
                .map(|b| {
                    let mut v = Value::obj();
                    v.set("beat", Value::str(b.id));
                    if b.repeats {
                        v.set("repeats", Value::Bool(true));
                    }
                    v.set("rule", Value::str(b.rule));
                    v.set("visual", Value::str(b.visual));
                    v.set("enter", Value::str(b.enter));
                    v
                })
                .collect(),
        ),
    );
    o
}

/// The sections, checked against the template: every beat known, in the
/// template's order, a beat repeated only where it may be, hook and cta
/// present.
fn check_sections<'a>(t: &'a Template, sections: &[Value]) -> Result<Vec<(&'a Beat, String, Option<String>)>, EditError> {
    if t.free {
        return check_free_sections(sections);
    }
    let mut out: Vec<(&Beat, String, Option<String>)> = Vec::new();
    let mut at = 0usize;
    for (i, s) in sections.iter().enumerate() {
        let id = s.get("beat").and_then(Value::as_str).ok_or_else(|| bad(&format!("sections[{i}].beat"), "required"))?;
        let text = s.get("text").and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).ok_or_else(|| bad(&format!("sections[{i}].text"), "required: what is said in this beat"))?;
        let pos = t.beats.iter().position(|b| b.id == id).ok_or_else(|| {
            bad(&format!("sections[{i}].beat"), format!("{} has the beats {}", t.id, t.beats.iter().map(|b| b.id).collect::<Vec<_>>().join(", ")))
        })?;
        let repeat = out.last().map(|(b, _, _)| b.id == id).unwrap_or(false);
        if pos < at || (pos == at && !out.is_empty() && !(repeat && t.beats[pos].repeats)) {
            return Err(bad(&format!("sections[{i}].beat"), format!("'{id}' is out of order: the beats run {}", t.beats.iter().map(|b| b.id).collect::<Vec<_>>().join(" → "))));
        }
        at = pos;
        let title = s.get("title").and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).map(str::to_string);
        out.push((&t.beats[pos], text.split_whitespace().collect::<Vec<_>>().join(" "), title));
    }
    for must in ["hook", "cta"] {
        if !out.iter().any(|(b, _, _)| b.id == must) {
            return Err(bad("sections", format!("a {} needs a {must} section", t.id)));
        }
    }
    Ok(out)
}

/// A free structure's sections: each names itself (`beat` is the writer's own label, e.g. "neden-onemli"),
/// in the story's order; at least an opening and an ending. The name becomes the chapter's title.
fn check_free_sections(sections: &[Value]) -> Result<Vec<(&'static Beat, String, Option<String>)>, EditError> {
    if sections.len() < 2 {
        return Err(bad("sections", "a free structure needs at least an opening and an ending"));
    }
    let last = sections.len() - 1;
    sections
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let name = s.get("beat").and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).ok_or_else(|| bad(&format!("sections[{i}].beat"), "required: this section's own name"))?;
            let text = s.get("text").and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).ok_or_else(|| bad(&format!("sections[{i}].text"), "required: what is said in this section"))?;
            let title = s.get("title").and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).unwrap_or(name);
            let role = if i == 0 { &FREE_OPENING } else if i == last { &FREE_ENDING } else { &FREE_MIDDLE };
            Ok((role, text.split_whitespace().collect::<Vec<_>>().join(" "), Some(title.to_string())))
        })
        .collect()
}

/// `start_from_template {template, sections: [{beat, text, title?}], language?}`
/// (title names the beat's chapter, e.g. a deep-dive chapter's question);
/// without a template, the templates themselves.
pub fn start(doc: &mut Document, args: &Value) -> Result<Value, EditError> {
    let Some(id) = args.get("template").and_then(Value::as_str) else {
        let mut r = Value::obj();
        r.set("templates", Value::Array(TEMPLATES.iter().map(describe).collect()));
        return Ok(r);
    };
    let t = TEMPLATES.iter().find(|t| t.id == id).ok_or_else(|| bad("template", format!("one of {}", TEMPLATES.iter().map(|t| t.id).collect::<Vec<_>>().join(", "))))?;
    let p = doc.project();
    if !p.words().is_empty() || p.tracks().iter().any(|tr| !tr.components().is_empty()) {
        return Err(bad("project", "a template starts a fresh project: open_project {path, create: true} first"));
    }
    let sections = check_sections(t, args.get("sections").and_then(Value::as_array).ok_or_else(|| bad("sections", "required: [{beat, text}]"))?)?;
    let (_, width, height) = crate::edits::FORMATS.iter().find(|(f, _, _)| *f == t.format).expect("template formats are known");
    let language = args.get("language").and_then(Value::as_str).unwrap_or("en");

    // Word ids restart at w1 with replace, one per whitespace-separated
    // word, so each section's first and last word are known before writing.
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut next = 1usize;
    for (_, text, _) in &sections {
        let n = text.split_whitespace().count();
        ranges.push((next, next + n - 1));
        next += n;
    }
    let mut ops = vec![
        // Beats are the film's structure, not titles to show: a template's
        // scenes carry their own chapter cards.
        EditOp::new("set_project_settings", Value::parse(&format!(r#"{{"width":{width},"height":{height},"chapterTitles":false}}"#)).unwrap()),
        EditOp::new("author_transcript", {
            let mut a = Value::obj();
            a.set("text", Value::str(&sections.iter().map(|(_, s, _)| s.as_str()).collect::<Vec<_>>().join("\n")));
            a.set("language", Value::str(language));
            a.set("replace", Value::Bool(true));
            a
        }),
    ];
    let mut count = std::collections::HashMap::new();
    for ((beat, _, named), (first, _)) in sections.iter().zip(&ranges) {
        let n = count.entry(beat.id).or_insert(0);
        *n += 1;
        let title = named.clone().unwrap_or_else(|| if beat.repeats { format!("{} {}", beat.id, n) } else { beat.id.to_string() });
        let mut chapter = Value::obj();
        chapter.set("title", Value::str(&title));
        chapter.set("time", Value::parse(&format!(r#"{{"wordId":"w{first}"}}"#)).unwrap());
        ops.push(EditOp::new("add_chapter", chapter));
    }
    if let Some((size, y, width)) = t.burned_captions {
        ops.push(EditOp::new(
            "add_component",
            Value::parse(&format!(
                r#"{{"componentId":"kineticWords","start":{{"seconds":0}},"end":{{"wordId":"w{}","offset":0.3}},"params":{{"position":{{"x":0.5,"y":{y}}},"width":{width},"size":{size}}}}}"#,
                next - 1
            ))
            .unwrap(),
        ));
    }
    ops.push(EditOp::new("add_music", Value::parse(&format!(r#"{{"mood":"{}","gainDB":{}}}"#, t.music, t.music_gain)).unwrap()));
    let result = doc.apply_edits(Some(&format!("start from {}", t.id)), None, &ops)?;

    let words = doc.project().words();
    let at = |n: usize| words.get(n - 1).map(|w| (w.start().seconds(), w.end().seconds())).unwrap_or((0.0, 0.0));
    let storyboard: Vec<Value> = sections
        .iter()
        .zip(&ranges)
        .map(|((beat, text, title), (first, last))| {
            let mut v = Value::obj();
            v.set("beat", Value::str(if t.free { title.as_deref().unwrap_or(beat.id) } else { beat.id }));
            v.set("role", Value::str(beat.id));
            if let Some(title) = title {
                v.set("title", Value::str(title));
            }
            v.set("firstWord", Value::str(&format!("w{first}")));
            v.set("lastWord", Value::str(&format!("w{last}")));
            v.set("start", Value::from_f64((at(*first).0 * 100.0).round() / 100.0));
            v.set("end", Value::from_f64((at(*last).1 * 100.0).round() / 100.0));
            v.set("text", Value::str(text));
            v.set("rule", Value::str(beat.rule));
            v.set("visual", Value::str(beat.visual));
            v.set("enter", Value::str(beat.enter));
            v
        })
        .collect();
    let mut r = describe(t);
    r.set("revision", Value::Int(result.revision as i64));
    r.set("storyboard", Value::Array(storyboard));
    r.set(
        "next",
        Value::str("Times are estimates until the voice is in: import_audio {file} aligns every word and the beats follow. Then build each beat's scene on its words (firstWord..lastWord) by its rule, visual and enter, write down why each choice, and look with preview_frames before render_video."),
    );
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sections(json: &str) -> Value {
        let mut a = Value::obj();
        a.set("template", Value::str("explainer-short"));
        a.set("language", Value::str("tr"));
        a.set("sections", Value::parse(json).unwrap());
        a
    }

    #[test]
    fn a_template_lays_out_beats_chapters_captions_and_music() {
        let mut doc = Document::new(crate::server::blank_project("Gün 2", true));
        let r = start(&mut doc, &sections(r#"[
            {"beat":"hook","text":"Telefonun seni dinliyor mu?"},
            {"beat":"setup","text":"Üç ayar var."},
            {"beat":"mechanism","text":"Birincisi mikrofon izni.","title":"Mikrofon"},
            {"beat":"mechanism","text":"İkincisi konum geçmişi."},
            {"beat":"cta","text":"Yarın görüşürüz."}]"#)).unwrap();
        let board = r.get("storyboard").and_then(Value::as_array).unwrap();
        assert_eq!(board.len(), 5);
        assert_eq!(board[0].get("firstWord").and_then(Value::as_str), Some("w1"));
        assert_eq!(board[0].get("lastWord").and_then(Value::as_str), Some("w4"));
        assert_eq!(board[2].get("firstWord").and_then(Value::as_str), Some("w8"));
        assert_eq!(board[4].get("lastWord").and_then(Value::as_str), Some("w15"));
        let p = doc.project();
        assert_eq!(p.words().len(), 15);
        assert_eq!(p.words()[7].text(), "Birincisi");
        let chapters = crate::reads::list_chapters(p);
        let titles: Vec<String> = chapters.get("chapters").and_then(Value::as_array).unwrap().iter()
            .map(|c| c.get("title").and_then(Value::as_str).unwrap().to_string()).collect();
        assert_eq!(titles, ["hook", "setup", "Mikrofon", "mechanism 2", "cta"]);
        assert!(p.tracks().iter().flat_map(|t| t.components().to_vec()).any(|c| c.get("componentId").and_then(Value::as_str) == Some("kineticWords")));
        assert!(p.tracks().iter().any(|t| t.role() == Some("music") && !t.audio_events().is_empty()));
        assert!(!p.settings().chapter_titles(), "beat names (hook, cta) must not show over the picture");
        assert!(start(&mut doc, &sections(r#"[{"beat":"hook","text":"x"},{"beat":"cta","text":"y"}]"#)).is_err(), "only on a fresh project");
        let mut long = Document::new(crate::server::blank_project("Derin", false));
        let mut a = Value::obj();
        a.set("template", Value::str("deep-dive"));
        a.set("sections", Value::parse(r#"[{"beat":"hook","text":"Bir iki."},{"beat":"chapter","text":"Üç dört.","title":"Soru"},{"beat":"cta","text":"Beş."}]"#).unwrap());
        let r = start(&mut long, &a).unwrap();
        assert!(r.get("captions").and_then(Value::as_str).unwrap().contains("export_subtitles"));
        assert!(!long.project().tracks().iter().flat_map(|t| t.components().to_vec()).any(|c| c.get("componentId").and_then(Value::as_str) == Some("kineticWords")), "a long video keeps captions out of the picture");
    }

    #[test]
    fn a_free_short_takes_the_story_s_own_sections() {
        let mut doc = Document::new(crate::server::blank_project("Free", true));
        let mut a = Value::obj();
        a.set("template", Value::str("short-free"));
        a.set("language", Value::str("tr"));
        a.set("sections", Value::parse(r#"[{"beat":"soru","text":"Telefonun seni dinliyor mu?"},{"beat":"deney","text":"Bir hafta boyunca kahve dedim."},{"beat":"cevap","text":"Reklamlar başka yerden geliyor."},{"beat":"dongu","text":"Peki telefonun seni dinliyor mu?"}]"#).unwrap());
        let r = start(&mut doc, &a).unwrap();
        let board = r.get("storyboard").and_then(Value::as_array).unwrap();
        let names: Vec<&str> = board.iter().filter_map(|b| b.get("beat").and_then(Value::as_str)).collect();
        assert_eq!(names, ["soru", "deney", "cevap", "dongu"], "the writer's own sections, in the story's order");
        let roles: Vec<&str> = board.iter().filter_map(|b| b.get("role").and_then(Value::as_str)).collect();
        assert_eq!(roles, ["opening", "part", "part", "ending"]);
        let chapters: Vec<String> = doc.project().root.get("chapters").and_then(Value::as_array).unwrap_or(&[]).iter().filter_map(|c| c.get("title").and_then(Value::as_str).map(str::to_string)).collect();
        assert_eq!(chapters, ["soru", "deney", "cevap", "dongu"]);
        // One section is not a story.
        let mut one = a.clone();
        one.set("sections", Value::parse(r#"[{"beat":"tek","text":"Bir cümle."}]"#).unwrap());
        let mut doc2 = Document::new(crate::server::blank_project("Free", true));
        assert!(start(&mut doc2, &one).is_err());
    }

    #[test]
    fn sections_must_follow_the_template() {
        let mut doc = Document::new(crate::server::blank_project("t", true));
        for (json, why) in [
            (r#"[{"beat":"setup","text":"a"},{"beat":"hook","text":"b"},{"beat":"cta","text":"c"}]"#, "out of order"),
            (r#"[{"beat":"hook","text":"a"},{"beat":"hook","text":"b"},{"beat":"cta","text":"c"}]"#, "out of order"),
            (r#"[{"beat":"hook","text":"a"},{"beat":"setup","text":"b"}]"#, "needs a cta"),
            (r#"[{"beat":"hook","text":"a"},{"beat":"twist","text":"b"},{"beat":"cta","text":"c"}]"#, "has the beats"),
        ] {
            let err = start(&mut doc, &sections(json)).unwrap_err();
            assert!(err.message().contains(why), "{json}: {}", err.message());
        }
        let list = start(&mut doc, &Value::obj()).unwrap();
        assert_eq!(list.get("templates").and_then(Value::as_array).map(|a| a.len()), Some(TEMPLATES.len()));
    }

    #[test]
    fn every_template_opens_on_a_hook_ends_on_a_cta_and_takes_one_section_per_beat() {
        for (i, t) in TEMPLATES.iter().enumerate() {
            assert!(TEMPLATES[..i].iter().all(|o| o.id != t.id), "{} is listed twice", t.id);
            if t.free {
                continue;
            }
            assert_eq!(t.beats.first().map(|b| b.id), Some("hook"), "{}", t.id);
            assert_eq!(t.beats.last().map(|b| b.id), Some("cta"), "{}", t.id);
            // One section per beat, a repeating beat twice: what a writer following the beats sends.
            let mut list = Vec::new();
            for b in t.beats {
                for _ in 0..if b.repeats { 2 } else { 1 } {
                    list.push(format!(r#"{{"beat":"{}","text":"{} words here"}}"#, b.id, b.id));
                }
            }
            let mut doc = Document::new(crate::server::blank_project("t", true));
            let mut args = Value::parse(&format!("{{\"template\":\"{}\",\"language\":\"tr\"}}", t.id)).unwrap();
            args.set("sections", Value::parse(&format!("[{}]", list.join(","))).unwrap());
            let board = start(&mut doc, &args).unwrap_or_else(|e| panic!("{}: {}", t.id, e.message()));
            assert!(board.get("storyboard").is_some() || board.get("beats").is_some(), "{}: {board:?}", t.id);
        }
    }
}
