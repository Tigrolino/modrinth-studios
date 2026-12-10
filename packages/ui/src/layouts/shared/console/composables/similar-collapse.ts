/**
 * Sylvite addition: folds runs of lines that only differ in their
 * numbers, like "Downloading paper.jar (26.0 MB of 52.8 MB)" counting up,
 * into the newest line plus a clickable "+N" that shows the rest.
 */
import type { LogLine } from '../types'
import { normalizeLogText } from './repeat-collapse'

const MORE_RE = / \+\d+$/
const LESS_RE = / -\d+$/
const STACK_FRAME_RE = /^\s|^(?:at |Caused by:|Suppressed:|\.\.\. \d+ more)/

function similarKey(line: LogLine): string | null {
	if (line.repeat || !/\d/.test(line.text) || STACK_FRAME_RE.test(line.text)) return null
	return normalizeLogText(line.text, true)
}

/** Whether `next` can fold into `last`, the line shown right before it. */
export function canFold(last: LogLine | undefined, next: LogLine): last is LogLine {
	if (!last || last.expanded || last.level !== next.level) return false
	const key = similarKey(next)
	return key !== null && key === similarKey(last)
}

/** `next` standing in for `last` and everything `last` already stood for. */
export function fold(last: LogLine, next: LogLine): LogLine {
	const earlier: LogLine = { text: last.text, level: last.level }
	return { ...next, similar: [...(last.similar ?? []), earlier] }
}

/** The marker shown after a folded line. */
export function foldMarker(line: LogLine): string {
	const count = line.similar?.length ?? 0
	if (count === 0) return ''
	return line.expanded ? ` -${count}` : ` +${count}`
}

/** Where the clickable marker sits in a row of console text, if it does. */
export function findFoldMarker(rowText: string): { start: number; length: number } | null {
	const trimmed = rowText.trimEnd()
	const match = trimmed.match(MORE_RE) ?? trimmed.match(LESS_RE)
	if (!match || match.index === undefined) return null
	return { start: match.index + 1, length: match[0].length - 1 }
}

/** The folded line a row of console text (marker included) belongs to. */
export function findFoldedLine(lines: LogLine[], rowText: string): LogLine | null {
	const text = rowText.trimEnd().replace(MORE_RE, '').replace(LESS_RE, '')
	for (let i = lines.length - 1; i >= 0; i--) {
		const line = lines[i]
		if (line.similar?.length && line.text.trimEnd() === text) return line
	}
	return null
}

/** Lines as they should be written, with expanded groups opened up. */
export function unfold(lines: LogLine[]): LogLine[] {
	if (!lines.some((line) => line.expanded && line.similar?.length)) return lines
	return lines.flatMap((line) =>
		line.expanded && line.similar?.length ? [...line.similar, line] : [line],
	)
}

/** Every line, hidden ones included, for sharing or copying the whole log. */
export function allLinesOf(lines: LogLine[]): LogLine[] {
	if (!lines.some((line) => line.similar?.length)) return lines
	return lines.flatMap((line) => (line.similar?.length ? [...line.similar, line] : [line]))
}
