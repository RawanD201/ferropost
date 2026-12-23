import { describe, it, expect } from 'vitest'
import { getAxisLabel, getChartTime, getRateAxisTop } from './utils'

const start = new Date(2026, 4, 3).getTime()

describe('getChartTime', () => {
  it('puts an hour on the day of the shown range', () => {
    expect(getChartTime('hourly', 0, start)).toBe('2026-05-03 00:00')
    expect(getChartTime('hourly', 15, start)).toBe('2026-05-03 15:00')
  })

  it('names days and months by their own time', () => {
    const day = new Date(2026, 1, 1, 12).getTime() / 1000
    expect(getChartTime('daily', day, start)).toBe('2026-02-01')
    expect(getChartTime('monthly', day, start)).toBe('2026-02')
  })
})

describe('getAxisLabel', () => {
  it('shows only the time of an hour', () => {
    expect(getAxisLabel('hourly', '2026-05-03 15:00')).toBe('15:00')
    expect(getAxisLabel('daily', '2026-02-01')).toBe('2026-02-01')
  })
})

describe('getRateAxisTop', () => {
  it('fits small rates', () => {
    expect(getRateAxisTop([])).toBe(4)
    expect(getRateAxisTop([0, 1.7])).toBe(4)
    expect(getRateAxisTop([12, 3])).toBe(20)
    expect(getRateAxisTop([41])).toBe(100)
  })
})
