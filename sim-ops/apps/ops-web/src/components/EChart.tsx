import type { CSSProperties } from "react";
import ReactECharts from "echarts-for-react";
import type { EChartsOption } from "echarts";

export interface EChartProps {
  option: EChartsOption;
  style?: CSSProperties;
  className?: string;
  testId?: string;
}

export function EChart({ option, style, className, testId }: EChartProps) {
  return (
    <div data-testid={testId}>
      <ReactECharts
        option={option}
        style={style ?? { height: 320, width: "100%" }}
        className={className}
        notMerge
        opts={{ renderer: "svg" }}
      />
    </div>
  );
}
