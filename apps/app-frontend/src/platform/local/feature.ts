/**
 * Modrinth Studios addition: request feature that answers every Archon /
 * Kyros request aimed at a server on this PC (`local-…` id or the fake
 * `….local.studio.invalid` node host) from Sylvite's local engine.
 *
 * Like PterodactylFeature it must sit before NodeAuthFeature in the list, so
 * it sees requests after the node URL is resolved and before the network.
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
