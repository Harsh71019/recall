import { useEffect, useRef } from 'react'
import { init, use, type ComposeOption } from 'echarts/core'
import { LineChart, ScatterChart, type LineSeriesOption, type ScatterSeriesOption } from 'echarts/charts'
import {
  GridComponent, TooltipComponent, LegendComponent, MarkLineComponent, MarkAreaComponent, AriaComponent,
  type GridComponentOption, type TooltipComponentOption, type LegendComponentOption, type AriaComponentOption,
} from 'echarts/components'
import { CanvasRenderer } from 'echarts/renderers'
import { calendarBursts, dayMs, type Series } from './analysis-data'

use([CanvasRenderer, LineChart, ScatterChart, GridComponent, TooltipComponent,
  LegendComponent, MarkLineComponent, MarkAreaComponent, AriaComponent])

type Option = ComposeOption<LineSeriesOption | ScatterSeriesOption | GridComponentOption
  | TooltipComponentOption | LegendComponentOption | AriaComponentOption>

function buildOptions(series: Series, adjusted: boolean): Option {
  const {points, bursts, plateauSession, baseline} = series.analysis
  const observed = points.filter(point => adjusted ? point.adjusted !== null : true)
  const observedPoints = observed.map(point => [point.day * dayMs, adjusted ? point.adjusted : point.value])
  const forecast = points.filter(point => point.fitted !== null).map(point => [point.day * dayMs, point.fitted])
  const excluded = observed.filter(point => !point.anchor).map(point => [point.day * dayMs, adjusted ? point.adjusted : point.value])
  const plateau = points.find(point => point.session === plateauSession)
  const weekly = !adjusted ? calendarBursts(bursts).map(burst => [burst.startDay * dayMs, burst.mean]) : []
  const tracks: (LineSeriesOption | ScatterSeriesOption)[] = [{
    name: adjusted ? 'Adjusted session' : 'Observed session', type: 'scatter',
    data: observedPoints, symbolSize: 6, itemStyle: {color: '#8ea9cf', opacity: 0.65},
    markLine: plateau && !adjusted ? {
      symbol: 'none', label: {show: false}, lineStyle: {color:'#818999', type:'dashed'},
      data: [{name:'Plateau', xAxis: plateau.day * dayMs}],
    } : undefined,
  }]
  if (!adjusted && forecast.length) tracks.push({
    name: 'Practice curve', type: 'line', data: forecast, showSymbol: false, lineStyle: {color:'#ab91fc', width:2},
    itemStyle: {color:'#ab91fc'},
  })
  if (excluded.length) tracks.push({
    name: 'Excluded from fit', type: 'scatter', data: excluded,
    symbol: 'diamond', symbolSize: 8, itemStyle: {color:'#f4ba7d'},
  })
  if (weekly.some(([,mean]) => mean !== null)) tracks.push({
    name: 'Weekly mean', type: 'line', data: weekly, connectNulls: false, symbolSize: 5,
    lineStyle: {color:'#4f8dff', width:3}, itemStyle: {color:'#4f8dff'},
  })
  const observedStart = observed[0]?.day
  const observedEnd = observed.at(-1)?.day
  if (adjusted && baseline && observedStart !== undefined && observedEnd !== undefined) {
    tracks.push({
      name: 'Baseline center', type:'line',
      data: [[observedStart * dayMs,baseline.center],[observedEnd * dayMs,baseline.center]],
      itemStyle:{color:'#ab91fc'}, lineStyle:{color:'#ab91fc',type:'dotted'},
      showSymbol:false,
      markArea: {
        silent: true, itemStyle:{color:'rgba(171,145,252,0.16)'},
        data: [[{coord: [observedStart * dayMs,baseline.center-baseline.standardDeviation]},
          {coord: [observedEnd * dayMs,baseline.center+baseline.standardDeviation]}]],
      },
    })
  }

  return {
    animation: false, useUTC: true,
    aria: { enabled: true, label: {description: `${series.metric.label} by date for the selected testing setup.`} },
    grid: { top:59, left:56, right:16, bottom:30 },
    tooltip: { trigger:'item', renderMode:'richText' },
    legend: { type:'scroll', top:5, textStyle:{color:'#d3dbea'}, pageTextStyle:{color:'#d3dbea'} },
    xAxis: { type:'time', axisLabel:{color:'#a7b3c8', hideOverlap:true} },
    yAxis: { type:'value', name:series.metric.unit, scale:true, axisLabel:{color:'#a7b3c8'},
      nameTextStyle:{color:'#a7b3c8'}, splitLine:{lineStyle:{color:'#283042'}} },
    series: tracks,
  }
}

export default function AnalysisChart({ series, adjusted }: {series: Series; adjusted: boolean}) {
  const host = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!host.current) return
    const chart = init(host.current)
    chart.setOption(buildOptions(series, adjusted))
    const observer = new ResizeObserver(() => chart.resize())
    observer.observe(host.current)
    return () => {
      observer.disconnect()
      chart.dispose()
    }
  }, [series, adjusted])

  return <div className="analysis-chart" ref={host} aria-label={series.metric.label + ' chart'} />
}
