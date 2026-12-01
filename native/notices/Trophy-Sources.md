# Trophy tracker evidence, 26 November 2026

The packaged catalog contains 55 PS5 entries in list order, including 28 hidden entries. The PS5 screen database displays *Maximum Withdrawal* (PSN trophy #39, twentieth entry in the screen database’s visible-only list) as visible silver. Preserve the legacy source slug `hidden-20` for identity, but omit the `hidden` flag. The trophy list has one platinum, two gold, six silver and 46 bronze entries.

The mission tracker looks at the ScriptGameCompletion block 0x5299e475 and its array 0x7ed0c5af. It matches the 32-bit content ID 0xea0ddfb4 and the saved completion type 0x56a4ee91. Types 1 and 3 include story missions. Types 2 and 3 include side missions. The comparison uses the game text and saved owner IDs. Alternative IDs for the same mission title count once. Chapter 3 tracks two titles. Named mission records indicate progress toward a trophy. Different stages can use different IDs, and a missing match leaves the outcome unknown. No PSN account data is in this comparison.

The two regions supplied for this project contain early-story saves. The native editor reported Gone Fishing on PPSA01547. On PPSA38500 it also found What's in the Bag? and Breakfast Run. Of the five side missions, Puff Puff Pass and Hometown Heroes have direct cross-checks from a recorded completion in the published research. Maritime Disputes, Delivery Day and Spin on This use game-labeled IDs whose appearance in a completed slot remains unconfirmed. The tracker displays only the count of matching IDs and the underlying uncertainty. The story ending includes several parts under the same name and a matching part does not establish chapter completion.

Sources

- https://gta6db.io/trophies (its own PS5 capture notes and public/hidden list)
- https://psn100.net/game-history/67008-grand-theft-auto-vi/BousfHearts (platform trophy list for a public profile)
- https://www.powerpyx.com/gta-6-grand-theft-auto-vi-trophy-guide-roadmap/ (direct-play guide to mission objectives)
- https://gtatown.com/creators/data/trophies.json (CC BY 4.0 dataset previously included in the catalog)
- https://github.com/NotHGM/gta6-hash-database/tree/142d9e6ea41483ddb558f89e67155f9fc57db8d3/data/save (researcher's mission, stat owner and field lists)
- https://github.com/NotHGM/save-garage/blob/4f38a96376257215c9609474b86ef762b1da0acd/engine/tasks.py (first-party tests of completion types on 15 local saves)
