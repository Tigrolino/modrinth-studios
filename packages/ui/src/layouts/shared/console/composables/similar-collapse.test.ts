import { describe, expect, it } from 'vitest'

import type { LogLine } from '../types'
import {
	canFold,
	findFoldedLine,
	findFoldMarker,
	fold,
	foldMarker,
	unfold,
} from './similar-collapse'

const line = (text: string): LogLine => ({ text, level: null })

function feed(texts: string[]): LogLine[] {
	const out: LogLine[] = []
	for (const text of texts) {
		const next = line(text)
		const last = out[out.length - 1]
		if (canFold(last, next)) out[out.length - 1] = fold(last, next)
		else out.push(next)
	}
	return out
}

describe('folding similar lines', () => {
	it('keeps the newest progress line and counts the rest', () => {
		const out = feed([
			'[Sylvite] Downloading paper.jar (26.0 MB of 52.8 MB)',
			'[Sylvite] Downloading paper.jar (28.0 MB of 52.8 MB)',
			'[Sylvite] Downloading paper.jar (52.8 MB of 52.8 MB)',
			'[Sylvite] Starting the server',
		])
		expect(out.map((l) => l.text)).toEqual([
			'[Sylvite] Downloading paper.jar (52.8 MB of 52.8 MB)',
			'[Sylvite] Starting the server',
		])
		expect(foldMarker(out[0])).toBe(' +2')
	})

	it('leaves different lines and stack frames alone', () => {
		expect(
			feed(['[10:00:00 INFO]: Alex joined the game', '[10:00:05 INFO]: Sam joined the game']),
		).toHaveLength(2)
		expect(feed(['\tat a.B.c(B.java:1)', '\tat a.B.c(B.java:2)'])).toHaveLength(2)
	})

	it('finds and opens a folded line from its row', () => {
		const out = feed(['Progress 1%', 'Progress 2%', 'Progress 3%'])
		const row = `${out[0].text}${foldMarker(out[0])}`
		expect(findFoldMarker(row)).toEqual({ start: 12, length: 2 })
		const found = findFoldedLine(out, row)
		expect(found).toBe(out[0])
		found!.expanded = true
		expect(unfold(out).map((l) => l.text)).toEqual(['Progress 1%', 'Progress 2%', 'Progress 3%'])
	})
})
