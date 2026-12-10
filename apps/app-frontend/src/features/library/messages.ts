import { defineMessages } from '@modrinth/ui'

export const libraryInstanceMessages = defineMessages({
	install: { id: 'app.library.instance.install', defaultMessage: 'Install' },
	installWithName: {
		id: 'app.library.instance.install-with-name',
		defaultMessage: 'Install {name}',
	},
	installing: { id: 'app.library.instance.installing', defaultMessage: 'Installing...' },
	selectWithName: {
		id: 'app.library.instance.select-with-name',
		defaultMessage: 'Select {name}',
	},
	deselectWithName: {
		id: 'app.library.instance.deselect-with-name',
		defaultMessage: 'Deselect {name}',
	},
	openWithName: {
		id: 'app.library.instance.open-with-name',
		defaultMessage: 'Open {name}',
	},
	hideFromLibrary: {
		id: 'app.library.instance.action.hide-from-library',
		defaultMessage: 'Hide from library',
	},
	showInLibrary: {
		id: 'app.library.instance.action.show-in-library',
		defaultMessage: 'Show in library',
	},
	sharedBy: {
		id: 'app.library.instance.shared-by',
		defaultMessage: 'Shared by {name}',
	},
	sharedByOwner: {
		id: 'app.library.instance.shared-by-owner',
		defaultMessage: 'Shared by <owner>{name}</owner>',
	},
	sharedByYou: {
		id: 'app.library.instance.shared-by-you',
		defaultMessage: 'Shared by you',
	},
})

export const archiveMessages = defineMessages({
	archive: { id: 'app.library.instance.action.archive', defaultMessage: 'Archive' },
	archiving: { id: 'app.library.instance.archiving', defaultMessage: 'Archiving...' },
	restore: { id: 'app.library.instance.action.restore', defaultMessage: 'Restore' },
	restoring: { id: 'app.library.instance.restoring', defaultMessage: 'Restoring...' },
	restoreWithName: {
		id: 'app.library.instance.restore-with-name',
		defaultMessage: 'Restore {name}',
	},
	archivedBadge: {
		id: 'app.library.instance.archived-badge',
		defaultMessage: 'Archived · {size}',
	},
	deleteForGood: {
		id: 'app.library.instance.action.delete-archived',
		defaultMessage: 'Delete',
	},
	swapTitle: {
		id: 'app.library.instance.archive-swap.title',
		defaultMessage: 'Swap with the one in your library?',
	},
	swapDescription: {
		id: 'app.library.instance.archive-swap.description',
		defaultMessage:
			'A copy of {name} is already in your library, for example because it was downloaded again. Swapping puts that copy in the archive and brings this one back. Nothing is deleted, and you can swap back any time.',
	},
	swapButton: {
		id: 'app.library.instance.archive-swap.button',
		defaultMessage: 'Swap',
	},
	linksNotRestoredTitle: {
		id: 'app.library.instance.links-not-restored.title',
		defaultMessage: '{name} is back, but some shortcuts are missing',
	},
	linksNotRestoredText: {
		id: 'app.library.instance.links-not-restored.text',
		defaultMessage:
			'{count, plural, one {A shortcut to another folder} other {# shortcuts to other folders}} couldn’t be recreated: {links}. The folders they pointed to weren’t touched, so you can make the shortcuts again yourself.',
	},
})
