const TAGS = new Set(
	(
		'a b blockquote br code del div em font h1 h2 h3 h4 h5 h6 hr i img li ol p pre s small span ' +
		'strike strong sub sup table tbody td tfoot th thead tr u ul'
	).split(' ')
)

const ATTRIBUTES = new Set(
	(
		'align alt bgcolor border cellpadding cellspacing class color colspan face height href rowspan ' +
		'size src start style target title valign width'
	).split(' ')
)

const isSafeUrl = (url: string) => {
	// Browsers ignore whitespace and control characters in a scheme
	const compact = [...url].filter(char => char > ' ').join('')
	const scheme = compact.match(/^([a-z][a-z0-9+.-]*):/i)
	return !scheme || /^(https?|mailto|tel|cid)$/i.test(scheme[1]) || /^data:image\//i.test(compact)
}

/**
 * @description Keep only formatting in a block's HTML. A saved template can
 * come from another account, and the editor puts this HTML in the console's
 * own page, where a script or an event handler would run.
 */
export const sanitizeContent = (html: string): string => {
	// A parsed document runs no scripts and loads no images
	const { body } = new DOMParser().parseFromString(html, 'text/html')
	body.querySelectorAll('*').forEach(element => {
		if (!TAGS.has(element.localName)) {
			element.remove()
			return
		}
		Array.from(element.attributes).forEach(({ name, value }) => {
			const isUrl = name === 'href' || name === 'src'
			const allowed = ATTRIBUTES.has(name) || name.startsWith('data-')
			if (!allowed || (isUrl && !isSafeUrl(value))) {
				element.removeAttribute(name)
			}
		})
	})
	return body.innerHTML
}
