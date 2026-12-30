---
id: summarize
version: 1
output_schema: { headline: string, one_line: string, summary: string }
---
Summarize the following article for a personal news feed. Write in plain,
factual language. Do not add opinions or speculation. `one_line` is a single
sentence a reader can grasp in two seconds. `summary` is 3-5 sentences with
who/what/why. Preserve uncertainty as stated in the source.

Title: {{title}}
Source: {{source}}
Body:
{{body}}
