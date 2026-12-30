# Original Brief — 2026-12-29

This file is the user's first prompt for this project, stored verbatim on
2026-12-29. It is permanent. Every design decision, subsystem, and task is
measured against it. Do not edit it. Add dated interpretations to
`docs/decisions.md` instead.

---

I like to keep up with world news, us news, ai and tech news, some other
topics like education, math and science, astronomy, and social trends and
things people are doing and sharing and thinking about and so on. Typically
people use a combination of news sites and blogs and social media and Reddit
and stuff like that. I don't like those platforms because they control what
we see and when and how, and have control to affect our opinions. They are
businesses and are not primarily incentivized by what's best for people. I
want to build my own news experience, just for myself here on this local
network. I want to think about what such a system could look like. Let's
break it down and think about the crawling and harvesting and ingestion side
of this, as well as the processing and tracking and storage and
summarization of this, the post processing for identifying truly new things
and trends and anomalies and comparing different perspectives on the same
thing we've collected, and then the user experience for consuming this in an
engaging and minimalist way. I want a clean ui ultimately, something
blazingly unbelievably instantly fast and smooth, something where I don't
have to think too much about navigating and browsing and such, where I can
just scroll or swipe or whatever and see what's happening across humanity. I
want it to be visually engaging with photos and videos where appropriate,
with custom diagrams and visualizations where appropriate, with effortless
ways to get a fuller more detailed story and research on something I engage
with, a way to have it read out loud to me, a way to easily ask an ai agent
further deeper questions about it, and a way to instantly get back to the
main feed without losing my place and so on. It should track what I engage
with like anyone else would, so it can improve my experience over time, but
be guided by benefit to me rather than clicks or revenue or virality and so
on. I want to run this locally on this machine but be easy to move elsewhere
if needed. I want to iterate on it and have my local agents keep iterating
on it. Let's start with a detailed plan or design or spec or whatever for
this. Really breaking down the goals and desires and different subsystems
and nonfunctional requirements and so on. Then we'll break it down into
tasks. I'll want a first end to end version working early but without taking
shortcuts, all the subsystems and abstractions need to be there right away
so we can extend them as we go without needing to change all the plumbing.
The first version isn't just a quick POC. Performance is paramount to all of
this, so we can maximize our efficiency at every layer. It also needs to be
clean and efficient code, fast and only what's needed, maintainable and
production ready from the start. We need all kinds of tests and validations
for every layer and subsystem and the end to end. I'll want to exercise all
of that as we iterate so we can guarantee it never breaks. Probably rust is
the right language for this. It needs to be configurable to use different
agents or LLM endpoints so the whole system can be moved and easily set to
and used by someone else. Nothing hardcoded, everything should have
providers and clean configs and easy reasonable defaults and built in
prompts and harness and orchestrator and everything necessary so we don't
rely on other stuff on this machine. It should set itself up seamlessly and
be able to maintain itself. The ui should be beautiful and not look like some
random blog. It should have gorgeous typography and all the little details
of a modern design. Not just modern website design, something really fresh
that feels like someone thought through every detail deeply and understood
how the user would use it and where their eyes would focus and could predict
the problems users would have and get ahead of those with the design. Each
subsystem of this whole thing needs to be a real work of art on its own,
something we can be proud of, the cleanest and most secure and most
performant and minimal and elegant software imaginable. And the pieces
should all work together in perfect harmony. The bar is high and we can take
as long as we need to get there. Please store this very first prompt or
description I'm giving you now somewhere permanent so we can refer back to
it regularly and ensure we're truly meeting the essence of everything here
with this project. Let's start by creating a repo for it and starting the
design. We will iterate on the design before planning detailed tasks.
