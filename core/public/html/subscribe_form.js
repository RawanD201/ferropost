// The form of subscribe_form.html: the token of its link goes with it, and
// every further field as one JSON object.
const form = document.getElementById('subscribeForm');
const token = new URLSearchParams(window.location.search).get('token');

form.action = '/api/subscribe/submit';
if (token) {
    const input = document.createElement('input');
    input.type = 'hidden';
    input.name = 'token';
    input.value = token;
    form.appendChild(input);
}

form.addEventListener('submit', () => {
    const attribs = {};
    for (const input of form.querySelectorAll('input')) {
        if (input.name && !['email', 'attribs', 'token'].includes(input.name)) {
            attribs[input.name] = input.value;
        }
    }
    form.elements.attribs.value = JSON.stringify(attribs);
});
