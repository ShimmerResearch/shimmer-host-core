# `common/vendor/`

Third-party code, checked in: the page has no build step and loads nothing from a CDN.

## `chart.umd.min.js`

|         |                                                                  |
| ------- | ---------------------------------------------------------------- |
| Library | [Chart.js](https://www.chartjs.org)                              |
| Version | **4.5.1** (pinned)                                               |
| Build   | UMD, minified: defines the global `Chart`                        |
| Licence | MIT (its header is kept at the top of the file)                  |
| Source  | the upstream `chart.umd.min.js` of `chart.js@4.5.1`, byte for byte |

The page loads it before any module that uses it, so that the global exists first:

```html
<script src="./common/vendor/chart.umd.min.js"></script>
<script type="module" src="./app.js"></script>
```

`common/plot.js` reads the global `Chart` rather than importing it, and does so lazily (inside
`createStreamPlot`), so the module still imports on a page that has not loaded the script.

### The pin is deliberate

`common/plot.js` depends on behaviour that is version-specific:

- `parsing: false` with `normalized: true` and pre-sorted `{x, y}` point arrays mutated in
  place: the fast path that makes a 512 Hz stream affordable;
- the built-in `decimation` plugin with `algorithm: "min-max"`, which applies only to a dataset
  on a linear x scale with parsing disabled.

Don't swap in a CDN copy or bump the version without re-checking a high-rate stream on real
hardware for dropped points and rising frame times. The version is stated here and in the file's
header; keep the two in step.
