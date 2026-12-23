/**
 * Which pages an account may open. The server says which (`/account/me`) and
 * refuses the rest itself; this keeps them out of the way.
 */

/** Whether `path` is one of `pages` or below one; `/` stands for every page */
export const canOpen = (pages: string[], path: string) =>
	pages.some(page => page === '/' || path === page || path.startsWith(`${page}/`))

/** The page to open instead of one that is not allowed: a neighbour, else the first */
export const nearestPage = (pages: string[], path: string) => {
	const section = `/${path.split('/')[1]}`
	return pages.find(page => page.startsWith(`${section}/`)) || pages[0] || '/'
}

/** Whether a menu entry leads anywhere for this account */
export const canOpenSection = (pages: string[], path: string) =>
	canOpen(pages, path) || pages.some(page => page.startsWith(`${path}/`))
