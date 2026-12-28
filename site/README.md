# The website

Plain pages, one style sheet, two scripts, no framework and no trackers. `build.py` puts them together in `site/dist` and takes every
figure from the result files in this repository, so new results only need a new build.

```sh
python3 site/build.py                          # needs Python 3.9 or later and git
python3 -m http.server -d site/dist 8000       # then open http://localhost:8000
```

| File | What it does |
|---|---|
| `facts.py` | reads the results. A figure whose source is gone stops the build |
| `build.py` | writes the pages, `sitemap.xml`, `feed.xml`, `robots.txt`, `llms.txt`, `llms-full.txt` and `data/results.json` |
| `tomarkdown.py` | makes the Markdown copy of each page, `index.html.md` beside its `index.html` |
| `paper.py` | makes a page of `paper/sangam.tex`, with the figures cut out of its PDF (needs poppler's tools; without them the captions stay) |
| `pages/` | the words. `{{ … }}` holds a figure; `story.json` and `questions.json` hold the story and the answers |
| `static/js/river.js` | the river maps, drawn from a fixed seed |
| `static/js/site.js` | the race, the job charts, the walk through a run, the story's river |
| `capture.py` | asks the real compiler about the example lines and keeps its answers in `data/compiler.json`, and runs `programs/` on the real files for `data/examples.json`. Run it when the language changes |
| `crawl.py` | visits the live site as search engines and AI agents do, after every publishing, and says what is wrong |
| `static/google….html` | shows Google that the site is the author's. It must stay, unchanged: Google looks again from time to time |
| `fonts.mjs`, `images.mjs` | made `static/fonts` and `static/img`. Only needed when those change |
| `config.json` | the address, and whether visitors can open the repository |

Without JavaScript the pages keep their text, tables and figures. The charts show their last state.

`.github/workflows/site.yml` builds the site and puts it on GitHub Pages. It runs on every push that changes something the site shows.
Fonts: Newsreader, Anek Latin, Commit Mono, Tiro Devanagari and Tiro Telugu, all under the SIL Open Font License; the licences are beside them.
