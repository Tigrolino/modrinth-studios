/**
 * Answers Archon and Kyros requests for servers on this PC from Sylvite's engine.
 * Must sit before NodeAuthFeature, like PterodactylFeature.
 */
import { AbstractFeature, type RequestContext } from '@modrinth/api-client'

import { findLocalServerId, isLocalNodeUrl, isLocalServerId } from './ids'
import { handleLocalRequest } from './router'

export class LocalServerFeature extends AbstractFeature {
	constructor() {
		super({ enabled: true })
	}

	shouldApply(): boolean {
		return true
	}

	async execute<T>(next: () => Promise<T>, context: RequestContext): Promise<T> {
		const url = context.url ?? ''
		const api = context.options.api

		if (isLocalNodeUrl(url)) {
			const serverId = findLocalServerId(url)
			if (serverId) return (await handleLocalRequest(context, serverId, 'node')) as T
		}

		if (api === 'archon') {
			const scope = context.options.params?.scope
			if (
				context.path.replace(/^\//, '') === 'sync' &&
				typeof scope === 'string' &&
				isLocalServerId(scope.replace(/^server:/, ''))
			) {
				return (await handleLocalRequest(context, scope.replace(/^server:/, ''), 'sync')) as T
			}
			const serverId = findLocalServerId(context.path)
			if (serverId) return (await handleLocalRequest(context, serverId, 'archon')) as T
		}

		return next()
	}
}
