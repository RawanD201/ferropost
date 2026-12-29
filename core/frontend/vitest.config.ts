import { defineConfig } from 'vitest/config'
import vue from '@vitejs/plugin-vue'
import vueJsx from '@vitejs/plugin-vue-jsx'
import AutoImport from 'unplugin-auto-import/vite'
import Components from 'unplugin-vue-components/vite'
import { NaiveUiResolver } from 'unplugin-vue-components/resolvers'
import { resolve } from 'path'

const here = import.meta.dirname

export default defineConfig({
	plugins: [
		{
			name: 'route-modules',
			enforce: 'pre',
			// The router collects its pages with a function only the bundler has
			transform: (code, id) =>
				id.endsWith('/src/router/router.ts')
					? code.replace(
							"import.meta.webpackContext('./modules',",
							`((files, { regExp }) =>
								Object.assign(path => files[path.replace('./', './modules/')], {
									keys: () =>
										Object.keys(files)
											.map(path => path.replace('./modules/', './'))
											.filter(path => regExp.test(path)),
								}))(import.meta.glob(['./modules/*.ts', '!./modules/*.test.ts'], { eager: true }),`
						)
					: undefined,
		},
		vue(),
		vueJsx(),
		AutoImport({
			dts: false,
			imports: ['vue', 'vue-router', 'vue-i18n'],
		}),
		Components({
			dts: false,
			dirs: ['src/components/**/*'],
			extensions: ['vue', 'tsx'],
			resolvers: [NaiveUiResolver()],
		}),
	],
	define: {
		'import.meta.env.API_URL_PREFIX': JSON.stringify('/api'),
	},
	resolve: {
		alias: {
			'@': resolve(here, 'src'),
			'@images': resolve(here, 'src/assets/images'),
		},
	},
	test: {
		globals: true,
		environment: 'happy-dom',
		// The first test of a page loads all of it, which takes a busy computer a while
		testTimeout: 30_000,
		include: ['{src,build}/**/*.{test,spec}.{ts,tsx}'],
		// What the server refuses is told in a message; a page need not catch it
		onUnhandledError: error => !('success' in error && error.success === false),
		css: { include: [/styles\/variables\.scss$/] },
		setupFiles: [resolve(here, 'src/test/setup.ts')],
		coverage: {
			provider: 'v8',
			include: ['src/**/*.{ts,tsx,vue}'],
			exclude: ['src/**/*.d.ts', 'src/**/*.test.ts', 'src/test/**'],
			reporter: ['text-summary', 'json-summary'],
			// What is reached. Raise them with new tests, never lower them.
			thresholds: { lines: 54.7, statements: 53.4, functions: 48.1, branches: 43.5 },
		},
	},
})
