# Visual retrieval evaluation

Each line in queries.txt has one target image, numbered from zero. Numeric basenames carry no labels. The engine test has text embeddings and OCR off. The database approximation test uses the same 13 images with 4,096 synthetic noise vectors. Color variants, similar dashboard layouts and two editor themes are intentionally difficult negatives. This small set does not represent the distribution of a personal library.

Images 0 through 9 are original synthetic diagrams, mock applications and illustrations. Images 10 through 12 come from [scikit-image v0.24.0](https://github.com/scikit-image/scikit-image/tree/v0.24.0/skimage/data). See [source credits](https://github.com/scikit-image/scikit-image/blob/v0.24.0/skimage/data/_fetchers.py).

- 10 uses coffee.png by Rachel Michetti, courtesy of Pikolo Espresso Bar, CC0.
- 11 uses chelsea.png by Stefan van der Walt, CC0.
- 12 uses rocket.jpg by SpaceX, Falcon 9 DSCOVR launch, public domain.

For developer regeneration, put the three original files in one directory. Run `python3 scripts/benchmarks/visual_fixture.py /path/to/directory` with Pillow and DejaVu Sans. It generates the drawings and reduces photographs to at most 448 pixels per side. Tests and packaging checks use the committed pixels with no downloads or font dependency.
