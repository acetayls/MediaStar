// CueStar: OSC addresses (apps/cuestar/src/osc.rs), variables, feedbacks and presets.
// CueStar triggers take no argument; cue and media numbers start at 1.

import { combineRgb } from '@companion-module/base'
import { barOptions, formatTime, oscBool, progressBar, truthy } from './util.js'

const WHITE = combineRgb(255, 255, 255)
const BLACK = combineRgb(0, 0, 0)
const RED = combineRgb(200, 0, 0)
const GREEN = combineRgb(0, 150, 0)
const ORANGE = combineRgb(230, 130, 0)
const GREY = combineRgb(50, 50, 50)

const onOffOpt = {
	type: 'dropdown',
	id: 'state',
	label: 'State',
	default: 'toggle',
	choices: [
		{ id: 'on', label: 'On' },
		{ id: 'off', label: 'Off' },
		{ id: 'toggle', label: 'Toggle' },
	],
}
const TRANSITIONS = [
	{ id: 'cut', label: 'Cut' },
	{ id: 'black', label: 'Through black' },
	{ id: 'fade', label: 'Crossfade' },
]

const i = (value) => [{ type: 'i', value: Math.max(1, Math.round(Number(value))) }]

export function actions(self) {
	const send = (path, args = []) => self.sendOsc(path, args)
	const st = (path) => self.state.get(path)
	const wanted = (state, path) => (state === 'on' ? true : state === 'off' ? false : !truthy(st(path)))
	return {
		black: {
			name: 'Output to black',
			options: [],
			callback: () => send('/noir'),
		},
		drops_reset: {
			name: 'Reset the dropped frames counter',
			options: [],
			callback: () => send('/output/drops/reset'),
		},
		ndi: {
			name: 'NDI output: on / off',
			options: [onOffOpt],
			// Toggle: CueStar switches its own state (no argument), even if ours is stale.
			callback: ({ options }) => send('/ndi/on', options.state === 'toggle' ? [] : oscBool(options.state === 'on')),
		},
		cuelist: {
			name: 'Cue list: transport',
			options: [
				{
					type: 'dropdown',
					id: 'action',
					label: 'Action',
					default: 'go',
					choices: [
						{ id: 'go', label: 'GO (cue in standby, or resume)' },
						{ id: 'goback', label: 'GO BACK (undo the last GO: fade it out, cue back in standby)' },
						{ id: 'play', label: 'Play' },
						{ id: 'pause', label: 'Pause' },
						{ id: 'toggle', label: 'Play / pause' },
						{ id: 'stop', label: 'Stop' },
						{ id: 'next', label: 'Next cue in standby' },
						{ id: 'prev', label: 'Previous cue in standby' },
					],
				},
			],
			callback: ({ options }) => send(`/cuelist/${options.action}`),
		},
		cuelist_standby: {
			name: 'Cue list: put cue number in standby',
			options: [{ type: 'number', id: 'cue', label: 'Cue', default: 1, min: 1, max: 9999 }],
			callback: ({ options }) => send('/cuelist/standby', i(options.cue)),
		},
		cuelist_goto: {
			name: 'Cue list: go to cue number now',
			options: [{ type: 'number', id: 'cue', label: 'Cue', default: 1, min: 1, max: 9999 }],
			callback: ({ options }) => send('/cuelist/goto', i(options.cue)),
		},
		cuelist_loop: {
			name: 'Cue list: loop on / off',
			options: [onOffOpt],
			callback: ({ options }) => send('/cuelist/loop', oscBool(wanted(options.state, '/cuelist/loop'))),
		},
		cuelist_text: {
			name: 'Cue list: text of Text cue number',
			options: [
				{ type: 'number', id: 'cue', label: 'Cue (a Text cue)', default: 1, min: 1, max: 9999 },
				{ type: 'textinput', id: 'text', label: 'Text (\\n for a new line)', default: '', useVariables: true },
			],
			callback: async ({ options }) => {
				const text = (await self.parseVariablesInString(String(options.text ?? ''))).replace(/\\n/g, '\n')
				send('/cuelist/text', [...i(options.cue), { type: 's', value: text }])
			},
		},
		cuelist_transition: {
			name: 'Cue list: transition of the cue in standby',
			options: [
				{ type: 'dropdown', id: 'kind', label: 'Transition', default: 'fade', choices: TRANSITIONS },
				{ type: 'number', id: 'secs', label: 'Duration (s)', default: 1, min: 0.1, max: 10, step: 0.1 },
			],
			callback: ({ options }) =>
				send('/cuelist/transition', [
					{ type: 's', value: options.kind },
					{ type: 'f', value: Number(options.secs) },
				]),
		},
		slideshow: {
			name: 'Slideshow: transport',
			options: [
				{
					type: 'dropdown',
					id: 'action',
					label: 'Action',
					default: 'toggle',
					choices: [
						{ id: 'play', label: 'Play' },
						{ id: 'pause', label: 'Pause' },
						{ id: 'toggle', label: 'Play / pause' },
						{ id: 'stop', label: 'Stop' },
						{ id: 'next', label: 'Next media' },
						{ id: 'prev', label: 'Previous media' },
					],
				},
			],
			callback: ({ options }) => send(`/diaporama/${options.action}`),
		},
		presentation: {
			name: 'Presentation: transport',
			options: [
				{
					type: 'dropdown',
					id: 'action',
					label: 'Action',
					default: 'next',
					choices: [
						{ id: 'start', label: 'Start from the first page' },
						{ id: 'start_here', label: 'Start from the selected page' },
						{ id: 'next', label: 'Next page' },
						{ id: 'prev', label: 'Previous page' },
						{ id: 'first', label: 'First page' },
						{ id: 'last', label: 'Last page' },
						{ id: 'black', label: 'Black screen / back to the page' },
						{ id: 'stop', label: 'Stop' },
					],
				},
			],
			callback: ({ options }) => send(`/presentation/${options.action}`),
		},
		presentation_goto: {
			name: 'Presentation: go to page number',
			options: [{ type: 'number', id: 'n', label: 'Page', default: 1, min: 1, max: 9999 }],
			callback: ({ options }) => send('/presentation/goto', i(options.n)),
		},
		slideshow_goto: {
			name: 'Slideshow: go to media number',
			options: [{ type: 'number', id: 'n', label: 'Media', default: 1, min: 1, max: 99999 }],
			callback: ({ options }) => send('/diaporama/goto', i(options.n)),
		},
		slideshow_hide: {
			name: 'Slideshow: hide / show media number',
			options: [
				{
					type: 'number',
					id: 'n',
					label: 'Media (in the list, hidden media included)',
					default: 1,
					min: 1,
					max: 99999,
				},
				{
					type: 'dropdown',
					id: 'state',
					label: 'State',
					default: 'toggle',
					choices: [
						{ id: 'hide', label: 'Hide' },
						{ id: 'show', label: 'Show' },
						{ id: 'toggle', label: 'Toggle' },
					],
				},
			],
			callback: ({ options }) =>
				send(
					'/diaporama/hide',
					options.state === 'toggle' ? i(options.n) : [...i(options.n), ...oscBool(options.state === 'hide')],
				),
		},
		slideshow_setting: {
			name: 'Slideshow: setting on / off',
			options: [
				{
					type: 'dropdown',
					id: 'setting',
					label: 'Setting',
					default: 'shuffle',
					choices: [
						{ id: 'shuffle', label: 'Shuffle' },
						{ id: 'loop', label: 'Loop' },
						{ id: 'recursive', label: 'Include sub-folders' },
						{ id: 'video_sound', label: 'Video sound' },
						{ id: 'manual', label: 'Manual advance' },
					],
				},
				{
					type: 'dropdown',
					id: 'on',
					label: 'State',
					default: 'on',
					choices: [
						{ id: 'on', label: 'On' },
						{ id: 'off', label: 'Off' },
					],
				},
			],
			callback: ({ options }) => send(`/diaporama/settings/${options.setting}`, oscBool(options.on === 'on')),
		},
		slideshow_photo_duration: {
			name: 'Slideshow: photo duration',
			options: [{ type: 'number', id: 'secs', label: 'Duration (s)', default: 5, min: 1, max: 60 }],
			callback: ({ options }) =>
				send('/diaporama/settings/photo_duration', [{ type: 'f', value: Number(options.secs) }]),
		},
		slideshow_fit: {
			name: 'Slideshow: fit',
			options: [
				{
					type: 'dropdown',
					id: 'fit',
					label: 'Fit',
					default: 'contain',
					choices: [
						{ id: 'contain', label: 'Contain' },
						{ id: 'cover', label: 'Cover' },
						{ id: 'auto', label: 'Auto' },
					],
				},
			],
			callback: ({ options }) => send('/diaporama/settings/fit', [{ type: 's', value: options.fit }]),
		},
		slideshow_folder: {
			name: 'Slideshow: folder to play',
			options: [
				{
					type: 'textinput',
					id: 'folder',
					label: 'Folder (path on the CueStar computer)',
					default: '',
					useVariables: true,
				},
			],
			callback: async ({ options }) => {
				const folder = await self.parseVariablesInString(String(options.folder ?? ''))
				if (folder.trim()) send('/diaporama/settings/folder', [{ type: 's', value: folder }])
			},
		},
	}
}

// ------------------------------------------------------------------ variables

const VARS = [
	['media', 'Media on screen'],
	['time', 'Media position'],
	['remaining', 'Media time left'],
	['cue_standby', 'Number of the cue in standby'],
	['cue_name', 'Cue in standby'],
	['cue_running', 'Last cue started'],
	['cue_count', 'Cue count'],
	['slide_index', 'Slideshow: media number'],
	['slide_count', 'Slideshow: media count'],
	['slide_next', 'Slideshow: NEXT media'],
	['slide_next_in', 'Slideshow: time before the next media'],
	['pres_index', 'Presentation: page on screen'],
	['pres_count', 'Presentation: page count'],
	['pres_next', 'Presentation: page that "next" will show'],
	['ndi_on', 'NDI output on (1 / 0)'],
	['ndi_receivers', 'NDI receivers connected'],
	['owner', 'Module on the output (cuelist, diaporama, presentation)'],
]

export function variableDefinitions() {
	return VARS.map(([variableId, name]) => ({ variableId, name }))
}

export function variableValues(state) {
	const g = (p) => state.get(p)
	const str = (v) => (v === undefined || v === null ? '' : String(v))
	const pos = (v) => (typeof v === 'number' && v > 0 ? String(v) : '')
	return {
		media: str(g('/media')),
		time: formatTime(g('/time')),
		remaining: formatTime(g('/remaining')),
		cue_standby: pos(g('/cuelist/standby')),
		cue_name: str(g('/cuelist/standby_name')),
		cue_running: str(g('/cuelist/running_name')),
		cue_count: str(g('/cuelist/cues')),
		slide_index: pos(g('/diaporama/index')),
		slide_count: str(g('/diaporama/count')),
		slide_next: str(g('/diaporama/next_name')),
		slide_next_in: formatTime(g('/diaporama/next_in')),
		pres_index: pos(g('/presentation/index')),
		pres_count: str(g('/presentation/count')),
		pres_next: pos(g('/presentation/next_page')),
		ndi_on: state.has('/ndi/on') ? (truthy(g('/ndi/on')) ? '1' : '0') : '',
		ndi_receivers: str(g('/ndi/receivers')),
		owner: str(g('/owner')),
	}
}

// ------------------------------------------------------------------ feedbacks

export function feedbacks(self) {
	const g = (p) => self.state.get(p)
	return {
		paused: {
			type: 'boolean',
			name: 'Cue list is paused',
			defaultStyle: { bgcolor: ORANGE, color: BLACK },
			options: [],
			// CueStar 0.0.3+ publishes the pause of each module; before, only the output pause
			// (which the slideshow shares): a running slideshow is then left out.
			callback: () =>
				self.state.has('/cuelist/paused')
					? truthy(g('/cuelist/paused'))
					: truthy(g('/paused')) && String(g('/media') ?? '') !== '' && !(Number(g('/diaporama/index')) > 0),
		},
		slideshow_paused: {
			type: 'boolean',
			name: 'Slideshow is paused',
			defaultStyle: { bgcolor: ORANGE, color: BLACK },
			options: [],
			callback: () =>
				self.state.has('/diaporama/paused')
					? truthy(g('/diaporama/paused'))
					: truthy(g('/paused')) && Number(g('/diaporama/index')) > 0,
		},
		slideshow_running: {
			type: 'boolean',
			name: 'Slideshow is running',
			defaultStyle: { bgcolor: GREEN, color: WHITE },
			options: [],
			callback: () => Number(g('/diaporama/index')) > 0,
		},
		presentation_on_air: {
			type: 'boolean',
			name: 'Presentation page on screen',
			defaultStyle: { bgcolor: GREEN, color: WHITE },
			options: [],
			callback: () => Number(g('/presentation/index')) > 0,
		},
		ndi_on: {
			type: 'boolean',
			name: 'NDI output is on',
			defaultStyle: { bgcolor: GREEN, color: WHITE },
			options: [],
			callback: () => truthy(g('/ndi/on')),
		},
		on_screen: {
			type: 'boolean',
			name: 'A media is on screen (not black)',
			defaultStyle: { bgcolor: GREEN, color: WHITE },
			options: [],
			callback: () => String(g('/media') ?? '') !== '',
		},
		black: {
			type: 'boolean',
			name: 'Output is black',
			defaultStyle: { bgcolor: RED, color: WHITE },
			options: [],
			callback: () => self.connected && String(g('/media') ?? '') === '',
		},
		cuelist_loop: {
			type: 'boolean',
			name: 'Cue list loop is on',
			defaultStyle: { bgcolor: ORANGE, color: BLACK },
			options: [],
			callback: () => truthy(g('/cuelist/loop')),
		},
		progress: {
			type: 'advanced',
			name: 'Progress bar',
			description: 'Bar at the bottom of the button: position in the media on screen.',
			options: [...barOptions],
			callback: ({ options: o, image }) => {
				const time = Number(g('/time'))
				const left = Number(g('/remaining'))
				const fraction = String(g('/media') ?? '') !== '' && left >= 0 && time + left > 0 ? time / (time + left) : -1
				return progressBar(fraction, o.colour, o.height, image)
			},
		},
		cue_standby_is: {
			type: 'boolean',
			name: 'Cue in standby is number',
			defaultStyle: { bgcolor: combineRgb(0, 80, 160), color: WHITE },
			options: [{ type: 'number', id: 'cue', label: 'Cue', default: 1, min: 1, max: 9999 }],
			callback: ({ options }) => Number(g('/cuelist/standby')) === Number(options.cue),
		},
	}
}

// ------------------------------------------------------------------ presets

export function presets(self) {
	const L = self.label
	const v = (id) => `$(${L}:${id})`
	const out = {}
	const button = (id, category, name, text, steps, fb = [], style = {}) => {
		out[id] = {
			type: 'button',
			category,
			name,
			style: { text, size: 'auto', color: WHITE, bgcolor: GREY, ...style },
			steps,
			feedbacks: fb,
		}
	}
	const press = (actionId, options = {}) => [{ down: [{ actionId, options }], up: [] }]

	const c = 'CueStar: cue list'
	button(
		'go',
		c,
		'GO (cue in standby)',
		`GO\\n${v('cue_standby')} ${v('cue_name')}`,
		press('cuelist', { action: 'go' }),
		[],
		{
			bgcolor: combineRgb(0, 90, 0),
		},
	)
	button('goback', c, 'GO BACK (undo the last GO)', 'GO\\nBACK', press('cuelist', { action: 'goback' }), [], {
		bgcolor: combineRgb(160, 90, 0),
	})
	button('prev', c, 'Previous cue', 'PREV\\nCUE', press('cuelist', { action: 'prev' }))
	button('next', c, 'Next cue', 'NEXT\\nCUE', press('cuelist', { action: 'next' }))
	button('toggle', c, 'Play / pause', `PLAY\\nPAUSE\\n${v('remaining')}`, press('cuelist', { action: 'toggle' }), [
		{ feedbackId: 'paused', options: {} },
		{ feedbackId: 'progress', options: { colour: 0xffffff, height: 6 } },
	])
	button('stop', c, 'Stop', 'STOP', press('cuelist', { action: 'stop' }))
	button('black', c, 'Black', 'BLACK', press('black'), [{ feedbackId: 'black', options: {} }])
	button('loop', c, 'Loop', 'LOOP', press('cuelist_loop', { state: 'toggle' }), [
		{ feedbackId: 'cuelist_loop', options: {} },
	])
	button('ndi', c, 'NDI output on / off', `NDI\\n${v('ndi_receivers')} RX`, press('ndi', { state: 'toggle' }), [
		{ feedbackId: 'ndi_on', options: {} },
	])
	button(
		'now',
		c,
		'Now playing',
		`${v('cue_running')}\\n${v('time')} / -${v('remaining')}`,
		[{ down: [], up: [] }],
		[
			{ feedbackId: 'on_screen', options: {} },
			{ feedbackId: 'progress', options: { colour: 0xffffff, height: 6 } },
		],
	)

	const d = 'CueStar: slideshow'
	button(
		'sl_toggle',
		d,
		'Play / pause',
		`PLAY\\nPAUSE\\n${v('slide_index')}/${v('slide_count')}`,
		press('slideshow', { action: 'toggle' }),
		[
			{ feedbackId: 'slideshow_running', options: {} },
			{ feedbackId: 'slideshow_paused', options: {} },
		],
	)
	button('sl_prev', d, 'Previous media', 'PREV', press('slideshow', { action: 'prev' }))
	button(
		'sl_next',
		d,
		'Next media (NEXT name, time before it)',
		`NEXT\\n${v('slide_next')}\\n${v('slide_next_in')}`,
		press('slideshow', { action: 'next' }),
	)
	button('sl_stop', d, 'Stop', 'STOP', press('slideshow', { action: 'stop' }))

	const p = 'CueStar: presentation'
	const onAir = [{ feedbackId: 'presentation_on_air', options: {} }]
	button('pr_start', p, 'Start from the first page', 'START', press('presentation', { action: 'start' }), onAir, {
		bgcolor: combineRgb(0, 90, 0),
	})
	button('pr_here', p, 'Start from the selected page', 'START\\nHERE', press('presentation', { action: 'start_here' }))
	button('pr_prev', p, 'Previous page', 'PREV\\nPAGE', press('presentation', { action: 'prev' }))
	button(
		'pr_next',
		p,
		'Next page (page on screen, NEXT page)',
		`NEXT PAGE\\n${v('pres_index')}/${v('pres_count')}\\nNEXT ${v('pres_next')}`,
		press('presentation', { action: 'next' }),
		onAir,
	)
	button('pr_first', p, 'First page', 'FIRST\\nPAGE', press('presentation', { action: 'first' }))
	button('pr_last', p, 'Last page', 'LAST\\nPAGE', press('presentation', { action: 'last' }))
	button('pr_black', p, 'Black screen / back to the page', 'BLACK\\nSCREEN', press('presentation', { action: 'black' }))
	button('pr_stop', p, 'Stop', 'STOP', press('presentation', { action: 'stop' }))
	return out
}
