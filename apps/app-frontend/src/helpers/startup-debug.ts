import { useDebugLogger } from '@modrinth/ui'

const debug = useDebugLogger('Startup')

/** Startup steps are logged on every launch until the app is up, so slow starts show in the log. */
let startupFinished = false

function log(event: string, details: Record<string, unknown>) {
	if (import.meta.env.DEV) {
		debug(
			event,
			JSON.stringify({
				at: new Date().toISOString(),
				sinceNavigationMs: Math.round(performance.now()),
				...details,
			}),
		)
		return
	}
	if (startupFinished) return
	console.info(
		`[Startup] ${event} ${JSON.stringify({ sinceNavigationMs: Math.round(performance.now()), ...details })}`,
	)
}

export function debugStartup(event: string, details: Record<string, unknown> = {}): void {
	log(event, details)
	if (event === 'Splash fade completed') startupFinished = true
}

export async function traceStartupStep<T>(label: string, run: () => Promise<T>): Promise<T> {
	if (startupFinished && !import.meta.env.DEV) return run()
	const startedAt = performance.now()
	const timer = setTimeout(() => {
		log('Step still pending', {
			label,
			elapsedMs: Math.round(performance.now() - startedAt),
		})
	}, 2000)
	try {
		const result = await run()
		log('Step completed', { label, elapsedMs: Math.round(performance.now() - startedAt) })
		return result
	} catch (error) {
		log('Step failed', {
			label,
			elapsedMs: Math.round(performance.now() - startedAt),
			errorType: error instanceof Error ? error.name : typeof error,
		})
		throw error
	} finally {
		clearTimeout(timer)
	}
}
