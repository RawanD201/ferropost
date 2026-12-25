// The page unsubscribe.html: the lists of the person the link belongs to.
const byId = id => document.getElementById(id);

function showSuccess(message) {
    byId('tips_success').textContent = message;
    byId('container').hidden = true;
    byId('success').hidden = false;
}

function showError(message) {
    byId('error').textContent = message || pageText('wrong');
    byId('error').hidden = false;
}

// Older links also carry the API addresses to call; those are ignored, as
// anyone can write a link.
const jwt = new URLSearchParams(window.location.search).get('jwt');

function post(url, body) {
    return fetch(url + '?lang=' + pageLanguage, {
        method: 'POST',
        headers: {
            'Content-Type': 'application/json',
        },
        body: JSON.stringify(body),
    }).then(response => {
        if (!response.ok) {
            throw new Error();
        }
        return response.json();
    });
}

function renderLists(lists) {
    if (lists.length === 0) {
        byId('empty').hidden = false;
        return;
    }
    const options = byId('reasonOptions');
    const all = byId('selectAll');
    const boxes = lists.map(list => {
        const label = document.createElement('label');
        const box = document.createElement('input');
        label.className = 'group';
        box.type = 'checkbox';
        box.name = 'reason';
        box.value = list.id;
        label.append(box, list.name);
        options.appendChild(label);
        return box;
    });
    all.addEventListener('change', () => {
        boxes.forEach(box => {
            box.checked = all.checked;
        });
    });
    options.addEventListener('change', () => {
        all.checked = boxes.every(box => box.checked);
    });
    byId('lists').hidden = false;
}

window.onload = function () {
    post('api/unsubscribe/user_group', { jwt: jwt })
        .then(res => {
            if (res.success) {
                renderLists(res.data || []);
            } else {
                showError(res.msg);
            }
        })
        .catch(() => showError())
        .finally(() => {
            byId('loading').hidden = true;
        });
};

byId('lists').onsubmit = function (e) {
    e.preventDefault();
    byId('error').hidden = true;
    const chosen = Array.from(document.querySelectorAll('input[name="reason"]:checked')).map(box => box.value);
    if (chosen.length === 0) {
        showError(pageText('chooseOne'));
        return;
    }
    byId('submit').disabled = true;
    post('api/unsubscribe', { jwt: jwt, group_id: chosen })
        .then(res => {
            if (res.success) {
                showSuccess(res.msg);
            } else {
                showError(res.msg);
            }
        })
        .catch(() => showError())
        .finally(() => {
            byId('submit').disabled = false;
        });
};
