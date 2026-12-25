import { icons as lucide } from '@iconify-json/lucide'
import { defineConfig } from 'unocss'
import presetWind3 from '@unocss/preset-wind3'
import presetIcons from '@unocss/preset-icons'
import transformerDirectives from '@unocss/transformer-directives'

export default defineConfig({
	content: {
		filesystem: ['src/**/*.{vue,tsx,jsx}', 'src/layout/navigation.ts'],
	},
	presets: [
		presetWind3({ preflight: false }),
		presetIcons({
			prefix: 'i-',
			// Given here: the plugin does not look for them when it runs inside VS Code
			collections: { lucide: () => lucide },
			extraProperties: {
				display: 'inline-flex',
			},
		}),
	],
	transformers: [transformerDirectives({ enforce: 'pre' })],
	theme: {
		colors: {
			primary: 'var(--color-primary-1)',
			primaryHover: 'var(--color-primary-hover-1)',
			brand: 'var(--color-brand-1)',
			success: 'var(--color-success-1)',
			error: 'var(--color-error-1)',
			warning: 'var(--color-warning-1)',
			basic: 'var(--color-text-1)',
			default: 'var(--color-text-2)',
			desc: 'var(--color-text-3)',
		},
		fontFamily: {
			mono: 'var(--font-mono)',
		},
	},
	shortcuts: {
		'flex-center': 'flex items-center justify-center',
	},
})
