# The paper

[sangam.pdf](sangam.pdf) is the current draft, in the IEEE conference format. Development stopped on 28 December 2026 and all results are in. The author hasn't checked it yet, and it hasn't been submitted anywhere.

`make` rebuilds everything: `build.py` turns the raw results in this repository into every number, table and plot
(`gen/`), then LaTeX sets the text. After new results land, `make` is the whole update, plus a look at the sentences
around the numbers. `make pages` also writes each page as a picture to `out/pages`, to check the layout by eye.

It needs Python 3 and TeX Live. On Debian or Ubuntu:

    apt-get install latexmk cm-super texlive-latex-extra texlive-publishers texlive-science texlive-pictures \
        texlive-fonts-extra texlive-bibtex-extra texlive-plain-generic poppler-utils

| | |
|---|---|
| `sangam.tex` | the text |
| `style.tex` | fonts, colours and plot settings; one colour for each tool everywhere |
| `figs/` | the nine figures, drawn from `gen/` as vectors |
| `build.py` | reads the results, writes `gen/`; stops when a results page no longer says what it expects |
| `check_store.py` | tries the five ways in which a stored answer was once wrong, into `data/store.json` |
| `measure_compile.py` | times the compiler on the example programs, into `data/compile.json` |
| `refs.bib` | the references |

In the text `\val{name}` prints a number from `gen/numbers.tex`; a name that doesn't exist stops the build. A few figures
that a cited page gives only in words are typed in the text.

**Open before any submission:** the author's affiliation and contact on page 1, and the acknowledgment. IEEE asks authors to
[disclose AI-generated content](https://open.ieee.org/author-guidelines-for-artificial-intelligence-ai-generated-text/) there,
with the system named and the sections listed. Both are marked in yellow in the PDF.
