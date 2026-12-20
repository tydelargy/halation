# hl-cli

The `halation` command.

```
halation develop IN.raw -o out.exr         Develop a raw to scene-linear.
halation film IN -o out.png -s STOCK       Run a raw or image through a film stock.
halation stocks [NAME]                     List stocks, or print one as TOML.
halation profile from-raw IN.raw -o p.toml Profile from the matrix in a raw file.
halation profile sample CHART.exr          Sample a 6x4 chart to CSV on stdout.
halation profile fit patches.csv -o p.toml Fit a profile to the ColorChecker.
halation synth -o scene.exr                Write the synthetic test scene.
halation info IN.raw                       Show what is in a raw file.
```

## `film`

```sh
halation film IN -o OUT [-s STOCK] [--view print|negative] [--max-edge N]
    [--negative-ev X] [--print-ev X] [--lights R,G,B]
    [--halation-scale X] [--grain A]
    [--ev X | --auto-exposure] [--wb ...] [--profile ...] [--demosaic ...] [--keep-highlights]
```

`STOCK` is a built-in name or the path of a stock TOML. The output format follows
the extension: `.png` and `.tif` are 16-bit sRGB, `.jpg` is 8-bit, `.exr` is linear
float.

## A profile for your camera

```sh
# Shoot a ColorChecker. Develop it with no profile, cropped to the chart.
halation develop chart.dng --profile none -o chart.exr
halation profile sample chart.exr --chart X,Y,W,H > patches.csv
halation profile fit patches.csv -o mycamera.toml --name "My camera"
halation film shot.dng --profile mycamera.toml -s neutral -o print.png
```

`fit` prints ΔE for each patch.

## Tests

`cargo nextest run -p hl-cli`. Integration tests run the real binary: synth then
film at the right size, every stock, stock file round trip, flags that change the
result, `--max-edge`, the negative view, exposure on ordinary images, a profile
sample and fit round trip, and failing exit codes with clear messages.
