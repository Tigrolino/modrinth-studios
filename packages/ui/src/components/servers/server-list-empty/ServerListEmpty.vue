<template>
	<!-- Modrinth Studios: reworked into two equal choices, your own Pterodactyl server or Modrinth Hosting. -->
	<div class="mx-auto flex w-full max-w-[56rem] flex-col gap-7 py-8">
		<div class="flex flex-col gap-1.5">
			<h1 class="m-0 text-3xl font-extrabold text-contrast">Hosting</h1>
			<p class="m-0 text-base text-secondary">
				{{
					$slots['self-hosted']
						? 'Run your Minecraft servers from Sylvite. Bring your own, or use Modrinth Hosting.'
						: 'Get a Minecraft server and run it from Sylvite.'
				}}
			</p>
		</div>

		<div
			v-if="$slots['self-hosted']"
			class="flex flex-wrap items-center gap-4 rounded-2xl border border-solid border-surface-4 bg-surface-2 p-5"
		>
			<div class="flex min-w-0 flex-1 flex-col gap-1.5">
				<div class="flex items-center gap-2">
					<HostingSourceTag source="local" />
					<span class="price-chip">Free</span>
				</div>
				<h2 class="m-0 text-xl font-semibold text-contrast">Host a server on this PC</h2>
				<p class="m-0 text-sm text-secondary">
					Pick the software and version, Sylvite sets up the rest. It runs while your computer is
					on.
				</p>
			</div>
			<Button type="colored" color="brand" @click="onClickLocal?.()">
				<MonitorIcon aria-hidden="true" />
				Host on this PC
			</Button>
		</div>

		<div class="grid gap-4" :class="$slots['self-hosted'] ? 'md:grid-cols-2' : ''">
			<div
				v-if="$slots['self-hosted']"
				class="own-card flex flex-col gap-4 rounded-2xl border border-solid p-5"
			>
				<div class="flex items-center justify-between gap-2">
					<HostingSourceTag source="pterodactyl" />
					<span class="price-chip">Free</span>
				</div>
				<div class="flex flex-col gap-1.5">
					<h2 class="m-0 text-xl font-semibold text-contrast">Connect your Pterodactyl server</h2>
					<p class="m-0 text-sm text-secondary">
						Already have a server with a Pterodactyl panel? On your own PC or from a host you rent
						from, connect it here.
					</p>
				</div>
				<ul class="m-0 flex list-none flex-col gap-2.5 p-0 text-primary">
					<li v-for="line in ownFeatures" :key="line" class="flex items-start gap-2.5">
						<CheckIcon class="mt-0.5 size-4 shrink-0 text-brand" aria-hidden="true" />
						{{ line }}
					</li>
				</ul>
				<div class="mt-auto">
					<Button type="colored" color="brand" @click="onClickSelfHosted?.()">
						<LinkIcon aria-hidden="true" />
						Connect Pterodactyl server
					</Button>
				</div>
				<slot name="self-hosted" />
			</div>

			<div
				class="flex flex-col gap-4 rounded-2xl border border-solid border-surface-4 bg-surface-2 p-5"
			>
				<div class="flex items-center justify-between gap-2">
					<HostingSourceTag source="modrinth" />
					<span v-if="startingPrice" class="price-chip">From {{ startingPrice }}/month</span>
				</div>
				<div class="flex flex-col gap-1.5">
					<h2 class="m-0 text-xl font-semibold text-contrast">Modrinth Hosting</h2>
					<p class="m-0 text-sm text-secondary">
						Modrinth's own paid servers. They host it, bill you and give support. Sylvite just shows
						it here.
					</p>
				</div>
				<ul class="m-0 flex list-none flex-col gap-2.5 p-0 text-primary">
					<li v-for="line in modrinthFeatures" :key="line" class="flex items-start gap-2.5">
						<CheckIcon class="modrinth-check mt-0.5 size-4 shrink-0" aria-hidden="true" />
						{{ line }}
					</li>
				</ul>
				<div class="mt-auto flex flex-wrap items-center gap-4">
					<Button @click="onClickNewServer?.()">
						<CardIcon aria-hidden="true" />
						See plans
					</Button>
					<AutoLink
						to="https://modrinth.com/hosting"
						target="_blank"
						class="flex items-center gap-1 font-semibold hover:brightness-125"
					>
						Learn more
						<ExternalIcon class="size-4 shrink-0" aria-hidden="true" />
					</AutoLink>
				</div>
			</div>
		</div>

		<p v-if="!loggedIn" class="m-0 text-center text-sm text-secondary">
			Already have a Modrinth server?
			<button
				class="cursor-pointer border-0 bg-transparent p-0 font-semibold text-primary hover:text-contrast hover:underline"
				@click="onClickSignIn?.()"
			>
				Sign in to Modrinth
			</button>
			and it shows up here.
		</p>
	</div>
</template>

<script setup lang="ts">
import { CardIcon, CheckIcon, ExternalIcon, LinkIcon, MonitorIcon } from '@modrinth/assets'

import AutoLink from '#ui/components/base/AutoLink.vue'
import { Button } from '#ui/components/base/buttons'

import HostingSourceTag from '../HostingSourceTag.vue'

defineProps<{
	onClickNewServer?: () => void
	onClickSignIn?: () => void
	/** Modrinth Studios: opens the "Connect Pterodactyl server" dialog. */
	onClickSelfHosted?: () => void
	/** Modrinth Studios: opens the "New server on this PC" setup. */
	onClickLocal?: () => void
	/** Cheapest Modrinth Hosting price per month, already formatted. */
	startingPrice?: string
	loggedIn?: boolean
}>()

const ownFeatures = [
	'Start, stop and see the console from Sylvite',
	'Files, backups and mods in one place',
	'No Modrinth account needed',
]

const modrinthFeatures = [
	'Nothing to set up, ready in minutes',
	'One-click mod and modpack installs',
	'Needs a Modrinth account',
]
</script>

<style scoped>
.own-card {
	border-color: color-mix(in srgb, var(--color-brand) 45%, transparent);
	background: linear-gradient(
		160deg,
		color-mix(in srgb, var(--color-brand) 10%, transparent),
		var(--surface-2) 55%
	);
}

.price-chip {
	display: inline-flex;
	align-items: center;
	height: 1.5rem;
	padding: 0 0.625rem;
	border-radius: 999px;
	background: var(--surface-4);
	color: var(--color-text-primary);
	font-size: 0.75rem;
	font-weight: 600;
	white-space: nowrap;
}

.modrinth-check {
	color: #1bd96a;
}

:global(.light-mode) .modrinth-check,
:global(.light) .modrinth-check {
	color: #00894a;
}
</style>
