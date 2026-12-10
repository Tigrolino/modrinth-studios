export type LogLevel = 'error' | 'warn' | 'info' | 'debug' | 'trace'

export interface LogLine {
	text: string
	level: LogLevel | null
	/** Set on the "repeated N more times" line that stands in for repeats of the entry above it. */
	repeat?: number
	/**
	 * Sylvite: earlier lines that only differed in their numbers (like
	 * download progress), oldest first. Only this newest one is shown until
	 * the group is expanded.
	 */
	similar?: LogLine[]
	/** Whether the lines in `similar` are shown above this one. */
	expanded?: boolean
}

export interface Log4jEvent {
	logger_name?: string
	level?: string
	thread_name?: string
	timestamp_millis?: number
	message?: string
	throwable?: string
}

export interface LogSource {
	id: string
	name: string
	live: boolean
}
