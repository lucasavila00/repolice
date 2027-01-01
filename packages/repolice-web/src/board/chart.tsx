// The jobs that ended in each five minutes. It has `echarts`, so it is a file of its own that loads later.
import { ChartLegend, ChartPalette, TimeseriesChart } from "@cloudflare/kumo";
import { BarChart } from "echarts/charts";
import { AriaComponent, BrushComponent, GridComponent, ToolboxComponent, TooltipComponent } from "echarts/components";
import * as echarts from "echarts/core";
import { CanvasRenderer } from "echarts/renderers";

import type { Ended } from "../contract.ts";
import { clock, instant, thousands } from "./texts.ts";

echarts.use([
  AriaComponent,
  BarChart,
  BrushComponent,
  CanvasRenderer,
  GridComponent,
  ToolboxComponent,
  TooltipComponent,
]);

export default function EndedChart({ ended, isDark }: { readonly ended: readonly Ended[]; readonly isDark: boolean }) {
  const part = (name: string, color: string, count: (slot: Ended) => number) => ({
    name,
    color,
    data: ended.map((slot): [number, number] => [instant(slot.from), count(slot)]),
  });
  const data = [
    part("Completed", ChartPalette.categorical(0, isDark), (slot) => slot.completed),
    part("Failed", ChartPalette.semantic("Attention", isDark), (slot) => slot.failed),
  ];
  return (
    <div className="flex flex-col gap-3">
      <TimeseriesChart
        echarts={echarts}
        type="bar"
        data={data}
        height={180}
        isDarkMode={isDark}
        xAxisTickFormat={clock}
        yAxisTickFormat={thousands}
        yAxisTickCount={3}
        yAxisMinInterval={1}
        tooltipTimestampFormat={clock}
        tooltipValueFormat={thousands}
        ariaDescription="The jobs that ended in each five minutes of the last two hours."
      />
      <div className="flex flex-wrap gap-x-5 gap-y-2">
        {data.map(({ name, color, data: slots }) => (
          <ChartLegend.SmallItem
            key={name}
            name={name}
            color={color}
            value={thousands(slots.reduce((sum, [, count]) => sum + count, 0))}
          />
        ))}
      </div>
    </div>
  );
}
