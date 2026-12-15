/**
 * The plot (bindings/CAPTURE.md): the chosen device's channels in panels by the start of their
 * names, over a window of 5, 10 or 30 s, calibrated or raw, with its event markers across every
 * panel, and Clear; then the Reception chart, a point a second for each device, for up to ten
 * minutes.
 */

import { useState } from 'react';
import { StyleSheet, Text, View, type LayoutChangeEvent } from 'react-native';
import Svg, { Line, Polyline, Text as SvgText } from 'react-native-svg';

import { markerLabels, type MarkerInput, type PlotMarker } from '@shimmerresearch/host-core/capture';
import { Format, type Channel } from '@shimmerresearch/host-core/logandstream';

import type { Device } from '../device';
import { formatted, percent, pointRate, type ReceptionPoint } from '../figures';
import { PLOT_PANELS, TRACE_COLOURS, plotPanel, type PlotPanel } from '../plot';
import { Button, Buttons, Choice, Muted, Section } from './controls';
import { useTheme, type Theme } from './theme';

const WINDOWS = [5, 10, 30];
const PANEL_HEIGHT = 140;
const AXIS = 46;
/** Points drawn per trace, however many samples the window holds. */
const POINTS = 300;
/** Recorded but not plotted: GSR's resistance swamps its conductance's axis, and its range is a code. */
const CSV_ONLY = new Set(['GSR_Skin_Resistance', 'GSR_Range']);
/** The host's own counters and the battery's estimate, which are not signals. */
const NOT_A_TRACE = /^(System_Timestamp\w*|Event_Marker|Batt_Percentage)$/;

const UNITS: Record<string, string> = { 'Degrees Celsius': '°C', 'm/(s^2)': 'm/s²' };
/** An event marker's colour, by its input: the button, the TTL input, neither. */
const MARKER_COLOURS: Record<MarkerInput, string> = { button: TRACE_COLOURS[0]!, ttl: TRACE_COLOURS[1]!, none: TRACE_COLOURS[2]! };
const unitText = (u: string): string => (u === 'no_units' ? '' : (UNITS[u] ?? u));

interface Trace {
  readonly index: number;
  readonly name: string;
  readonly units: string;
}

/** The panels of these channels, in CAPTURE.md's order, each with its traces of the kind chosen. */
function panelsOf(channels: readonly Channel[], calibrated: boolean): { panel: PlotPanel; traces: Trace[] }[] {
  const out = new Map<PlotPanel, Trace[]>();
  channels.forEach((c, index) => {
    if ((c.format === Format.CALIBRATED) !== calibrated || CSV_ONLY.has(c.name) || NOT_A_TRACE.test(c.name)) return;
    const panel = plotPanel(c.name);
    if (!panel) return;
    if (!out.has(panel)) out.set(panel, []);
    out.get(panel)!.push({ index, name: c.name, units: c.units });
  });
  return PLOT_PANELS.filter((p) => out.has(p)).map((panel) => ({ panel, traces: out.get(panel)! }));
}

/** A tick's text: few digits, whatever the scale. */
function tick(v: number): string {
  const a = Math.abs(v);
  if (a >= 10000) return v.toExponential(1);
  if (a >= 100) return v.toFixed(0);
  if (a >= 1) return v.toFixed(1);
  return v.toPrecision(2);
}

function Chart(props: {
  width: number;
  height: number;
  series: { colour: string; points: { x: number; y: number }[] }[];
  xMin: number;
  xMax: number;
  xLabel: (x: number) => string;
  t: Theme;
  /** The event markers on the time axis, in order along it: each a dashed line in its input's
   * colour, its words beside it where they do not sit on the label before. */
  markers?: readonly PlotMarker[];
}) {
  const { width, height, t } = props;
  const all = props.series.flatMap((s) => s.points.map((p) => p.y)).filter(Number.isFinite);
  let lo = all.length ? Math.min(...all) : 0;
  let hi = all.length ? Math.max(...all) : 1;
  const pad = (hi - lo) * 0.05 || Math.max(0.1, Math.abs(hi) * 0.05);
  lo -= pad;
  hi += pad;
  const plotW = Math.max(10, width - AXIS);
  const plotH = height - 18;
  const sx = (x: number): number => AXIS + ((x - props.xMin) / (props.xMax - props.xMin || 1)) * plotW;
  const sy = (y: number): number => plotH - ((y - lo) / (hi - lo)) * plotH;
  const yTicks = [lo + pad, (lo + hi) / 2, hi - pad];
  const xTicks = [props.xMin, (props.xMin + props.xMax) / 2, props.xMax];
  const markers = (props.markers ?? []).filter((m) => m.x >= props.xMin && m.x <= props.xMax);
  const markerPx = markers.map((m) => sx(m.x));
  const labelled = markerLabels(markerPx);
  return (
    <Svg width={width} height={height}>
      {yTicks.map((y, i) => (
        <Line key={`gy${i}`} x1={AXIS} x2={width} y1={sy(y)} y2={sy(y)} stroke={t.grid} strokeWidth={1} />
      ))}
      {yTicks.map((y, i) => (
        <SvgText key={`ty${i}`} x={AXIS - 4} y={sy(y) + 4} fontSize={10} fill={t.muted} textAnchor="end">
          {tick(y)}
        </SvgText>
      ))}
      {xTicks.map((x, i) => (
        <SvgText key={`tx${i}`} x={Math.min(width - 2, Math.max(AXIS, sx(x)))} y={height - 4} fontSize={10} fill={t.muted} textAnchor={i === 0 ? 'start' : i === 2 ? 'end' : 'middle'}>
          {props.xLabel(x)}
        </SvgText>
      ))}
      {props.series.map((s, i) => (
        <Polyline
          key={i}
          points={s.points.filter((p) => Number.isFinite(p.y)).map((p) => `${sx(p.x).toFixed(1)},${sy(p.y).toFixed(1)}`).join(' ')}
          fill="none"
          stroke={s.colour}
          strokeWidth={1.5}
        />
      ))}
      {markers.map((m, i) => (
        <Line key={`m${i}`} x1={markerPx[i]} x2={markerPx[i]} y1={0} y2={plotH} stroke={MARKER_COLOURS[m.input]} strokeWidth={1} strokeDasharray="4,3" />
      ))}
      {markers.map((m, i) =>
        labelled[i] ? (
          <SvgText key={`l${i}`} x={markerPx[i]! + 3} y={10} fontSize={10} fill={t.text}>
            {m.label}
          </SvgText>
        ) : null,
      )}
    </Svg>
  );
}

function Legend(props: { items: { colour: string; label: string }[] }) {
  const t = useTheme();
  return (
    <View style={styles.legend}>
      {props.items.map((it) => (
        <View key={it.label} style={styles.legendItem}>
          <View style={[styles.swatch, { backgroundColor: it.colour }]} />
          <Text style={[styles.legendText, { color: t.muted }]}>{it.label}</Text>
        </View>
      ))}
    </View>
  );
}

export function PlotView(props: { device: Device | null; devices: readonly Device[]; reception: ReadonlyMap<Device, ReceptionPoint[]> }) {
  const t = useTheme();
  const [windowSec, setWindowSec] = useState(10);
  const [calibrated, setCalibrated] = useState(true);
  const [width, setWidth] = useState(0);
  const onLayout = (e: LayoutChangeEvent): void => setWidth(e.nativeEvent.layout.width);
  const d = props.device;
  const channels = d?.channels ?? [];
  const panels = panelsOf(channels, calibrated);
  const samples = d ? d.ring.recent(windowSec, POINTS) : [];
  const last = samples.length ? samples[samples.length - 1]!.time : 0;

  return (
    <View onLayout={onLayout}>
      <Section title={d ? `Plot: ${d.target.name}` : 'Plot'}>
        <Buttons>
          <Choice label="Window" value={windowSec} options={WINDOWS.map((w) => ({ value: w, label: `${w} s` }))} onChange={setWindowSec} />
          <Choice
            label="Values"
            value={calibrated ? 'cal' : 'raw'}
            options={[
              { value: 'cal', label: 'calibrated' },
              { value: 'raw', label: 'raw' },
            ]}
            onChange={(v) => setCalibrated(v === 'cal')}
          />
          <Button title="Clear" kind="plain" onPress={() => d?.clearPlot()} disabled={!d} />
        </Buttons>
        {!d ? <Muted>Connect a device and start its stream to plot it.</Muted> : null}
        {d && d.overUsb ? <Muted>Not over USB: the dock protocol cannot stream.</Muted> : null}
        {d && !d.overUsb && samples.length === 0 ? <Muted>Start the stream to plot it.</Muted> : null}
        {width > 0 && samples.length > 0
          ? panels.map(({ panel, traces }) => {
              const units = [...new Set(traces.map((tr) => unitText(tr.units)).filter(Boolean))];
              return (
                <View key={panel} style={styles.panel}>
                  <Text style={[styles.panelTitle, { color: t.text }]}>
                    {panel}
                    {units.length === 1 ? ` (${units[0]})` : ''}
                  </Text>
                  <Chart
                    width={width - 26}
                    height={PANEL_HEIGHT}
                    t={t}
                    xMin={last - windowSec}
                    xMax={last}
                    xLabel={(x) => `${(x - last).toFixed(x === last ? 0 : 1)} s`}
                    markers={d?.markers.plot.list}
                    series={traces.map((tr, i) => ({
                      colour: TRACE_COLOURS[i % TRACE_COLOURS.length]!,
                      points: samples.map((s) => ({ x: s.time, y: s.values[tr.index]! })),
                    }))}
                  />
                  <Legend
                    items={traces.map((tr, i) => ({
                      colour: TRACE_COLOURS[i % TRACE_COLOURS.length]!,
                      label: `${tr.name}${units.length > 1 && unitText(tr.units) ? ` (${unitText(tr.units)})` : ''}`,
                    }))}
                  />
                </View>
              );
            })
          : null}
      </Section>
      <ReceptionChart devices={props.devices} reception={props.reception} width={width} />
    </View>
  );
}

/** A point a second for each device: the samples received in that second; the reception and the
 * worst delay over it, below. */
function ReceptionChart(props: { devices: readonly Device[]; reception: ReadonlyMap<Device, ReceptionPoint[]>; width: number }) {
  const t = useTheme();
  const shown = props.devices.filter((d) => (props.reception.get(d)?.length ?? 0) > 0);
  const all = shown.flatMap((d) => props.reception.get(d)!);
  const latest = all.length ? Math.max(...all.map((p) => p.at)) : 0;
  const earliest = all.length ? Math.min(...all.map((p) => p.at)) : 0;
  const colour = (i: number): string => TRACE_COLOURS[i % TRACE_COLOURS.length]!;
  const ago = (x: number): string => (x === latest ? 'now' : `${Math.round((x - latest) / 60) || Math.round(x - latest)}${Math.abs(x - latest) >= 60 ? ' min' : ' s'}`);
  return (
    <Section title="Reception">
      {shown.length === 0 || props.width === 0 ? (
        <Muted>A point a second for each device connected, for up to ten minutes.</Muted>
      ) : (
        <>
          <Text style={[styles.panelTitle, { color: t.text }]}>Samples received a second</Text>
          <Chart
            width={props.width - 26}
            height={PANEL_HEIGHT}
            t={t}
            xMin={Math.min(earliest, latest - 10)}
            xMax={latest}
            xLabel={ago}
            series={shown.map((d, i) => ({ colour: colour(i), points: props.reception.get(d)!.map((p) => ({ x: p.at, y: pointRate(p) })) }))}
          />
          <Text style={[styles.panelTitle, { color: t.text }]}>Reception (%)</Text>
          <Chart
            width={props.width - 26}
            height={PANEL_HEIGHT * 0.7}
            t={t}
            xMin={Math.min(earliest, latest - 10)}
            xMax={latest}
            xLabel={ago}
            series={shown.map((d, i) => ({ colour: colour(i), points: props.reception.get(d)!.map((p) => ({ x: p.at, y: percent(p.samples, p.missing) })) }))}
          />
          <Text style={[styles.panelTitle, { color: t.text }]}>Worst delay (ms)</Text>
          <Chart
            width={props.width - 26}
            height={PANEL_HEIGHT * 0.7}
            t={t}
            xMin={Math.min(earliest, latest - 10)}
            xMax={latest}
            xLabel={ago}
            series={shown.map((d, i) => ({ colour: colour(i), points: props.reception.get(d)!.map((p) => ({ x: p.at, y: p.worstDelayMs })) }))}
          />
          <Legend
            items={shown.map((d, i) => {
              const pts = props.reception.get(d)!;
              const rx = pts.reduce((n, p) => n + p.samples, 0);
              const miss = pts.reduce((n, p) => n + p.missing, 0);
              const worst = Math.max(...pts.map((p) => (Number.isFinite(p.worstDelayMs) ? p.worstDelayMs : 0)));
              return { colour: colour(i), label: `${d.target.name}: reception ${formatted(percent(rx, miss), 2)} %, worst delay ${formatted(worst, 0)} ms` };
            })}
          />
        </>
      )}
    </Section>
  );
}

const styles = StyleSheet.create({
  panel: { marginTop: 10 },
  panelTitle: { fontWeight: '600', marginBottom: 2 },
  legend: { flexDirection: 'row', flexWrap: 'wrap', gap: 10, marginTop: 2 },
  legendItem: { flexDirection: 'row', alignItems: 'center', gap: 4 },
  swatch: { width: 10, height: 3, borderRadius: 1 },
  legendText: { fontSize: 11 },
});
