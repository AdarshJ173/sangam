# `make` rebuilds the numbers and figures from the raw results, then the PDF.
sangam.pdf: numbers sangam.tex style.tex refs.bib $(wildcard figs/*.tex)
	latexmk -pdf -g -interaction=nonstopmode -outdir=out sangam.tex
	cp out/sangam.pdf sangam.pdf
numbers:
	python3 build.py
pages: sangam.pdf
	rm -rf out/pages && mkdir -p out/pages && pdftoppm -r 110 -png sangam.pdf out/pages/p
clean:
	rm -rf out
.PHONY: numbers pages clean
