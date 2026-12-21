$(document).ready(function () {
    let messages = $('div.mesgs');
    let inbox = messages.find('div.msg_history');
    let appIconUrlBase = 'image/';
    let appList = {};
    let numerologyList = [];
    let messageIds = [];
    let currentInvoiceIndex = null;
    let nodeInfo = null;
    let settings = null;
    let filters = {};
    let nostrPool = null;
    let nostrRelays = ["wss://relay.damus.io", "wss://nos.lol", "wss://relay.nostr.band"];
    let balanceTracker = null;
    let triggers = null;

    let config = {
        'listUrl': '/api/v1/boosts',
        'listType': 'boosts',
        'indexUrl': '/api/v1/index',
        'podcastsUrl': '/api/v1/podcasts',
        'singularName': 'boost',
        'pluralName': 'boosts',
        'filterName': 'filters',
        'effects': true,
    }

    //Get a boost list starting at a particular invoice index
    function getBoosts(startIndex, max, scrollToTop, old, shouldPew) {
        const lastIndex = $('div.outgoing_msg:first').data('msgid') ?? null;
        const boostIndex = startIndex ?? lastIndex;
        const noIndex = !Number.isInteger(boostIndex);

        max = max ?? 0;
        scrollToTop = scrollToTop ?? true;

        //Get current id set
        messageIds = [];
        $('div.outgoing_msg').map(function () {
            messageIds.push($(this).data('msgid'));
        });

        //Override shouldPew for receiving our first boost
        if ($('div.nodata').length && startIndex === 1) {
            shouldPew = true;
        }

        //Build the endpoint url
        const params = { index: boostIndex };

        if (max > 0) {
            params.count = max;
        }

        if (old) {
            params.old = true;
        }

        if (filters.podcast) {
            params.podcast = filters.podcast;
        }

        if (shouldPew) {
            params.triggers = true;
        }

        const url = config.listUrl + '?' + $.param(params);

        $.ajax({
            url: url,
            type: "GET",
            contentType: "application/json; charset=utf-8",
            dataType: "json",
            error: function (xhr) {
                if (xhr.status === 403) {
                    window.location.href = "/login";
                }
            },
            success: function (data) {
                renderBoosts(data, max, scrollToTop, shouldPew);

                if (data.length > 0) {
                    currentInvoiceIndex = Math.max(currentInvoiceIndex, ...data.map(a => a.index));
                }
            }
        });
    }

    function renderBoosts(data, max, scrollToTop, shouldPew) {
        data.forEach((element, index) => {
            if (messageIds.includes(element.index)) {
                return; // already in the list
            }

            let displayedMessageCount = $('div.outgoing_msg').length;

            let boostMessage = element.message || "";
            let boostSats = Math.trunc(element.value_msat_total / 1000) || Math.trunc(element.value_msat / 1000);
            let boostActualSats = Math.trunc(element.value_msat / 1000) || 0;
            let boostIndex = element.index;
            let boostAction = element.action;
            let boostApp = element.app;
            let boostPodcast = element.podcast;
            let boostEpisode = element.episode;
            let boostRemotePodcast = element.remote_podcast;
            let boostRemoteEpisode = element.remote_episode;
            let boostReplySent = element.reply_sent;
            let boostCustomValue = element.custom_value;
            let boostTlv = {};
            let boostReplyAddress;
            let boostReplyCustomKey;
            let boostReplyCustomValue;

            if (settings.hide_boosts && boostSats < settings.hide_boosts_below && config.pluralName != 'streams') {
                return; // boost amount lower than minimum
            }

            if (!settings.show_lightning_invoices && boostAction === 5) {
                return; // lightning invoices hidden
            }

            try {
                boostTlv = JSON.parse(element.tlv)
                boostReplyAddress = boostTlv.reply_address;
                boostReplyCustomKey = boostTlv.reply_custom_key || '';
                boostReplyCustomValue = boostTlv.reply_custom_value || '';
            }
            catch {}

            //Icon
            let appIcon = appList[unescapeHTML(boostApp).toLowerCase()] || {};
            let appIconUrl = appIconUrlBase + (appIcon.icon || 'unknown') + '.png';
            let appIconHref = appIcon.url || '#';

            //Person
            let boostPerson = "";
            if (config.pluralName == 'sent boosts' && boostTlv.name) {
                boostPerson = `to ${escapeHTML(boostTlv.name)}`;
            }
            else if (element.sender.trim() != "") {
                boostPerson = `from ${element.sender}`;
            }

            //Show sat amount and more info
            let boostDisplayAmount = numberFormat(boostSats) + " sats";
            let boostSentReceived = (config.pluralName == 'sent boosts' ? 'sent' : 'received');

            if (settings.show_received_sats) {
                boostDisplayAmount = `${numberFormat(boostActualSats)} sats ${boostSentReceived}`;
            }

            //If there is a difference between actual and stated sats, display it
            if ((boostSats != boostActualSats) && boostSats > 0 && boostActualSats > 0) {
                let boostMoreInfo = `${numberFormat(boostActualSats)} of ${numberFormat(boostSats)} sats ${boostSentReceived} after splits/fees.`;
                boostDisplayAmount = '<span class="more_info" title="' + boostMoreInfo + '">' + boostDisplayAmount + '</span>';
            }

            let boostSplitPercentage = '';
            if (settings.show_split_percentage) {
                const split = Math.round(100 * boostActualSats / boostSats);

                if (settings.show_received_sats) {
                    boostSplitPercentage = ' <small>(' + split + '% of ' + numberFormat(boostSats) + ' sats)</small>';
                }
                else {
                    boostSplitPercentage = ' <small>(' + split + '% split)</small>';
                }
            }

            let boostWalletInfo = '';
            if (settings.show_hosted_wallet_ids && boostCustomValue) {
                boostWalletInfo = `<small>[${escapeHTML(boostTlv.name ?? 'Wallet')} #${escapeHTML(boostCustomValue)}]</small>`;
            }

            //Show clock icon for automated boosts
            if (boostTlv && boostTlv.action == "auto") {
                boostDisplayAmount = `
                <span title="Automated boost">
                <svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" fill="currentColor" class="bi bi-clock" viewBox="0 0 16 16" style="vertical-align: bottom;">
                    <path d="M8.515 1.019A7 7 0 0 0 8 1V0a8 8 0 0 1 .589.022l-.074.997zm2.004.45a7.003 7.003 0 0 0-.985-.299l.219-.976c.383.086.76.2 1.126.342l-.36.933zm1.37.71a7.01 7.01 0 0 0-.439-.27l.493-.87a8.025 8.025 0 0 1 .979.654l-.615.789a6.996 6.996 0 0 0-.418-.302zm1.834 1.79a6.99 6.99 0 0 0-.653-.796l.724-.69c.27.285.52.59.747.91l-.818.576zm.744 1.352a7.08 7.08 0 0 0-.214-.468l.893-.45a7.976 7.976 0 0 1 .45 1.088l-.95.313a7.023 7.023 0 0 0-.179-.483zm.53 2.507a6.991 6.991 0 0 0-.1-1.025l.985-.17c.067.386.106.778.116 1.17l-1 .025zm-.131 1.538c.033-.17.06-.339.081-.51l.993.123a7.957 7.957 0 0 1-.23 1.155l-.964-.267c.046-.165.086-.332.12-.501zm-.952 2.379c.184-.29.346-.594.486-.908l.914.405c-.16.36-.345.706-.555 1.038l-.845-.535zm-.964 1.205c.122-.122.239-.248.35-.378l.758.653a8.073 8.073 0 0 1-.401.432l-.707-.707z"/>
                    <path d="M8 1a7 7 0 1 0 4.95 11.95l.707.707A8.001 8.001 0 1 1 8 0v1z"/>
                    <path d="M7.5 3a.5.5 0 0 1 .5.5v5.21l3.248 1.856a.5.5 0 0 1-.496.868l-3.5-2A.5.5 0 0 1 7 9V3.5a.5.5 0 0 1 .5-.5z"/>
                </svg>
                </span>` + boostDisplayAmount;
            }

            //Determine the numerology behind the sat amount
            boostNumerology = gatherNumerology(boostSats);

            //Generate remote item and link to podcastindex website if one exists
            let boostRemoteInfo = '';
            if (boostRemoteEpisode) {
                boostRemoteInfo = boostRemotePodcast + ' - ' + boostRemoteEpisode;

                if (boostTlv && typeof boostTlv.remote_feed_guid === 'string' && boostTlv.remote_feed_guid) {
                    let remoteFeedGuid = '';
                    try {
                        remoteFeedGuid = escapeHTML(encodeURIComponent(boostTlv.remote_feed_guid));
                    } catch (err) {}

                    if (remoteFeedGuid) {
                        boostRemoteInfo = `
                        - <a href="https://podcastindex.org/podcast/${remoteFeedGuid}" target="_blank" style="color: blue;">
                            ${boostRemoteInfo}
                        </a>`;
                    }
                }
            }

            //Generate podcast and episode label
            let boostPodcastEpisode = boostPodcast;
            if (boostEpisode) {
                boostPodcastEpisode += `- ${boostEpisode}`;
            }
            let timestamp = new Date(element.time * 1000);
            let dateTime = timestamp.toISOString();
            let localDateTime = timestamp.toLocaleString();

            // Generate pretty date and add link to tlv if it exists
            let boostTimestamp = prettyDate(dateTime);

            if (Object.keys(boostTlv).length > 0) {
                boostTimestamp = `
                <a href="#" style="color: blue" data-bs-toggle="modal" data-bs-target="#boostInfo">
                    ${boostTimestamp}
                </a>`;
            }

            $('div.nodata').remove();

            //Build the message element
            elMessage = `
            <div class="outgoing_msg message" data-msgid="${boostIndex}" style="width: 100%">
            <div class="sent_msg">
                <div class="sent_withd_msg">
                <span class="app">
                    <a href="${appIconHref}"><img src="${appIconUrl}" title="${boostApp}" alt="${boostApp}"></a>
                </span>
                <div class="float-end text-end">
                    <time class="time_date" datetime="${dateTime}" title="${localDateTime}">
                        ${boostTimestamp}
                    </time>
                    <div class="reply-to-boost-div mb-2">
                    </div>
                </div>
                <h5 class="sats">
                    ${boostDisplayAmount} ${boostPerson} ${boostNumerology} ${boostSplitPercentage} ${boostWalletInfo}
                </h5>
                <small class="podcast_episode">
                    ${boostPodcastEpisode}
                    <span class="remote_item">${boostRemoteInfo}</span>
                </small>
                <div class="boost-message" style="clear: both">
                    ${renderBoostMessage(boostMessage)}
                </div>
                </div>
            </div>
            </div>`;

            //Insert the message in the right spot
            if (displayedMessageCount == 0) {
                inbox.prepend(elMessage);
                //Scroll the list back up if necessary
                if (scrollToTop) {
                    inbox.scrollTop();
                }
            } else {
                //Get the closest matching id
                var prepend = false;
                let closestId = closest(messageIds, boostIndex);
                if (boostIndex < closestId) {
                    prepend = true;
                }

                if (prepend) {
                    $('div.outgoing_msg[data-msgid=' + closestId + ']').after(elMessage);

                } else {
                    $('div.outgoing_msg[data-msgid=' + closestId + ']').before(elMessage);

                    if (config.effects) {
                        shootConfetti(1500);
                    }
                }

            }

            // Show reply button for boosts/streams if reply address received
            if (boostReplyAddress && canReply() && (config.pluralName == 'boosts' || config.pluralName == 'streams')) {
                // Attach reply data to the message
                $('div.outgoing_msg[data-msgid=' + boostIndex + ']').data({
                    'index': boostIndex,
                    'podcast': unescapeHTML(boostPodcast),
                    'episode': unescapeHTML(boostEpisode),
                    'replyAddress': boostReplyAddress,
                    'replySender': unescapeHTML(element.sender),
                    'replyCustomKey': boostReplyCustomKey,
                    'replyCustomValue': boostReplyCustomValue,
                });

                renderReplyButton(boostIndex, boostReplySent);
            }

            // Show fetch button for invoices with payment metadata (RSS payment or Podcast Guru)
            let rssMarker = "rss::payment::";
            let guruMarker = "V4V: https://boost.podcastguru.io/";
            if (element.action === 5 && element.message &&
                (element.message.indexOf(rssMarker) !== -1 || element.message.indexOf(guruMarker) !== -1)) {
                renderFetchMetadataButton(boostIndex);
            }

            // Replace Nostr npub references with names
            if (boostMessage.indexOf('nostr:') !== -1) {
                replaceNostrReferences(boostMessage).then((message) => {
                    $('div.outgoing_msg[data-msgid=' + boostIndex + '] .boost-message').html(renderBoostMessage(message));
                });
            }

            //Update the tracking array
            messageIds.push(boostIndex);
            messageIds = messageIds.sort((a, b) => a - b);

            let now = new Date();

            if (shouldPew && config.effects && (now - timestamp) < 600000) { // if enabled/shouldPew and received within past 10 mins
                if (element.effects && element.effects.length > 0) {
                    triggers.handleTriggers(element.effects);
                }
            }
        });

        //Show a message if still building
        if ($('div.outgoing_msg').length == 0 && $('div.nodata').length == 0) {
            if (filters.podcast) {
                inbox.prepend('<div class="nodata"><p>No data found that matches your current filters.</p>' +
                    '<p>This screen will automatically refresh when new ' + config.pluralName + ' matching your filters are found.</p>' +
                    '<div class="lds-dual-ring"></div> Looking for ' + config.pluralName + ': <span class="invindex">' + currentInvoiceIndex + '</span>' +
                    '</div>');
            }
            else if (config.pluralName == 'boosts') {
                inbox.prepend('<div class="nodata"><p>No data to show yet. Building the initial database may take some time if you have many ' +
                    'transactions, or maybe you have not been sent any boostagrams yet?</p>' +
                    '<p>This screen will automatically refresh as boostagrams are sent to you.</p>' +
                    '<p><a href="https://podcastindex.org/apps">Check out a Podcasting 2.0 app to send boosts and boostagrams.</a></p>' +
                    '<div class="lds-dual-ring"></div> Looking for boosts: <span class="invindex">' + currentInvoiceIndex + '</span>' +
                    '</div>');
            }
            else if (config.pluralName == 'streams') {
                inbox.prepend('<div class="nodata"><p>No data to show yet. Building the initial database may take some time if you have many ' +
                    'transactions, or maybe you have not had any satoshis streamed to you yet?</p>' +
                    '<p>This screen will automatically refresh as satoshis are streamed to you.</p>' +
                    '<p><a href="https://podcastindex.org/apps">Check out a Podcasting 2.0 app to stream satoshis.</a></p>' +
                    '<div class="lds-dual-ring"></div> Looking for streams: <span class="invindex">' + currentInvoiceIndex + '</span>' +
                    '</div>');
            }
            else if (config.pluralName == 'sent boosts') {
                inbox.prepend('<div class="nodata"><p>No data to show yet. Building the initial database may take some time if you have many ' +
                    'transactions, or maybe you have not sent any satoshis from your node yet?</p>' +
                    '<p>This screen will automatically refresh as you send satoshis from your node.</p>' +
                    '<div class="lds-dual-ring"></div> Looking for sent boosts: <span class="invindex">' + currentInvoiceIndex + '</span>' +
                    '</div>');
            }
        }
        $('div.nodata span.invindex').text(currentInvoiceIndex);

        //Update the csv export link
        const bcount = $('div.outgoing_msg').length;
        const csvindex = $('div.outgoing_msg:first').data('msgid') ?? currentInvoiceIndex;
        const endex = $('div.outgoing_msg:last').data('msgid') ?? 1;

        $('span.csv a').attr('href', '/csv?list=' + config.listType + '&index=' + csvindex + '&count=' + bcount + '&old=true' + '&end=' + endex);

        //Load more link
        const isMore = (data.length == max);
        if (isMore && $('div.outgoing_msg').length > 0 && $('div.loadmore').length == 0) {
            inbox.append('<div class="loadmore"><a href="#">Show older ' + config.pluralName + '...</a></div>');
        }
    }

    //Determine any meaning behind this sat value
    function parseNumerology(value) {
        const numerology = []
        const substitutions = []

        let textValue = value.toString()

        // loop through numerology and capture matches
        numerologyList.forEach(item => {
            if (item.equality == '<' && value < item.amount) {
                numerology.push(item)
            }
            else if (item.equality == '>=' && value >= item.amount) {
                numerology.push(item)
            }
            else if (item.equality == '=' && value == item.amount) {
                numerology.push(item)
                textValue = ''
            }
            else if (item.equality == '=~') {
                const regex = new RegExp(item.amount, 'g')

                for (let match of textValue.matchAll(regex)) {
                    // replace match with X's to prevent further matches
                    const replace = match[0].replaceAll(new RegExp('[0-9]', 'g'), 'X')
                    textValue = textValue.replace(match[0], replace)

                    // keep track of where this was matched in the value
                    substitutions[match.index] = item

                    // add gap to fill in later
                    numerology.push(null)
                }
            }
        })

        // fill in substitutions in order of where they appear in the value
        let subs = Object.values(substitutions)

        numerology.forEach((item, idx) => {
            numerology[idx] = item || subs.shift()
        })

        return numerology
    };

    //Get the emojis that correspond to the donation amount
    function gatherNumerology(value) {
        const matches = parseNumerology(value);
        const emojis = matches.map(num => escapeHTML(num.emoji));
        const descriptions = matches.map(num => escapeHTML(num.description));

        // show meaning in mouse hover
        if (emojis) {
            numerology = '<span class="more_info" title="' + descriptions.join(', ') + '">' + emojis.join('') + '</span>';
        }

        return numerology;
    }

    //Animate some confetti on the page with a given duration interval in milliseconds
    function shootConfetti(time) {
        startConfetti();
        setTimeout(function () {
            stopConfetti();
        }, time);
    }

    //Get the current node alias and pubkey
    async function getNodeInfo() {
        nodeInfo = await $.get(`/api/v1/node_info`);
    }

    //Get configured settings
    async function getSettings() {
        settings = await $.get(`/api/v1/settings`);
    }

    //Replies need either the node (password set) or a WebLN browser wallet
    function canReply() {
        return (settings && settings.node_replies_enabled) || !!window.webln;
    }

    //Refresh the timestatmps of all the boosts on the list
    function updateTimestamps() {
        console.log("Updating timestamps...");
        $('time.time_date').each(function (_, el) {
            var $el = $(el);
            $el.find('a').text(prettyDate(new Date($el.attr('datetime'))));
        });
    }

    //Format the boost message
    function renderBoostMessage(message) {
        if (message.trim() == "") {
            return "";
        }

        const boostGifs = renderBoostGifs(message);

        return '' +
            '      <hr>' +
            '      <p><span class="boost-text">' + boostGifs + '</span></p>' +
            '';
    }

    // Link direct GIF URLs in a boost message, each with its own caret
    // toggle and collapsible image container. The message is HTML-escaped, so
    // URLs stop at &lt;/&gt; and keep escaped ampersands (valid inside attributes).
    function renderBoostGifs(message) {
        const expanded = !!settings.auto_expand_boost_gifs;
        const open = expanded ? ' open' : '';
        const label = expanded ? 'Hide image' : 'Show image';
        const urlPattern = /https?:\/\/(?:&#39;|&amp;|[^\s<>"'&])+/gi;

        let id = 0;

        return (message || '').replace(urlPattern, (match) => {
            const url = match.replace(/(?:&#39;s|&#39;|[),.;:!?])+$/i, '');
            if (!isGifUrl(url)) return match;

            const gifId = id++;
            const src = expanded ? ` src="${url}"` : ''; // collapsed GIFs load on first open

            const image = `
                <span class="boost-gif-container${open}" data-gif-id="${gifId}">
                    <img class="boost-gif"${src} data-src="${url}" alt="GIF" loading="lazy" decoding="async" referrerpolicy="no-referrer">
                </span>`;

            return `<a class="boost-gif-link" href="${url}" target="_blank" rel="noopener noreferrer">${url}</a>`
                + `<button type="button" class="boost-gif-toggle${open}" data-gif-id="${gifId}" aria-expanded="${expanded}" title="${label}">&#9654;</button>`
                + image
                + match.slice(url.length);
        });
    }

    // Check if a URL is a valid GIF URL
    function isGifUrl(url) {
        try {
            const parsed = new URL(unescapeHTML(url));

            // Browsers block http images on https pages (mixed content)
            if (parsed.protocol === 'http:' && window.location.protocol === 'https:') {
                return false;
            }

            return parsed.pathname.toLowerCase().endsWith('.gif');
        }
        catch {
            return false;
        }
    }

    // Expand or collapse the GIF block for this caret. The image is
    // fetched the first time the block opens.
    function toggleBoostGif($toggle) {
        const opening = $toggle.attr('aria-expanded') !== 'true';
        const $container = $toggle
            .closest('.boost-message')
            .find(`.boost-gif-container[data-gif-id="${$toggle.attr('data-gif-id')}"]`);
    
        if (opening) {
            const $img = $container.find('img.boost-gif');
            if (!$img.attr('src')) $img.attr('src', $img.attr('data-src'));
        }
    
        $container.toggleClass('open', opening);
        $toggle
            .toggleClass('open', opening)
            .attr({
                'aria-expanded': opening,
                title: opening ? 'Hide image' : 'Show image'
            });
    }

    //Set up nostr simplepool if resolve_nostr_refs enabled
    function initNostr() {
        if (settings.resolve_nostr_refs) {
            nostrPool = new NostrTools.SimplePool();
        }
    }

    //Resolve a nostr profile reference into a name
    async function resolveNostrName(ref) {
        if (!nostrPool || !ref.profile) return null;

        const cache = JSON.parse(localStorage.getItem("nostrNames")) || {};

        if (!cache[ref.profile.pubkey]) {
            const useRelays = ref.profile.relays.length ? ref.profile.relays : nostrRelays;
            const results = await nostrPool.querySync(useRelays, {
                authors: [ref.profile.pubkey],
                kinds: [0]
            });
            const event = results.find(result => result.pubkey === ref.profile.pubkey);

            if (!event) return null;

            const { display_name, name } = JSON.parse(event.content);

            cache[ref.profile.pubkey] = display_name || name;

            localStorage.setItem("nostrNames", JSON.stringify(cache));
        }

        return cache[ref.profile.pubkey]
    }

    //Replace nostr npubs with an njump link or actual name
    async function replaceNostrReferences(message) {
        const refs = NostrTools.parseReferences({content: message});

        for (let ref of refs) {
            const name = await resolveNostrName(ref);
            const displayName = name || ref.text;
            message = message.replace(ref.text, `<a href="https://njump.me/${escapeHTML(ref.text)}" target="_blank">${escapeHTML(displayName)}</a>`);
        }

        return message;
    }

    function initWebsocket() {
        balanceTracker = new BalanceTracker();
        triggers = new TriggerQueue();

        ws = new HelipadWebsocket((event, args) => {
            if (event == "balance") {
                balanceTracker.setBalance(args[0]);
            }
            else if (
                (event == "payment" && config.singularName == "sent boost") ||
                (event == "boost" && config.singularName == "boost") ||
                (event == "stream" && config.singularName == "stream")
            ) {
                //Skip live events that don't match the active podcast filter
                if (filters.podcast && unescapeHTML(args[0].podcast) !== filters.podcast) {
                    return;
                }

                renderBoosts([args[0]], 0, true, true);
            }
        });
    }

    //Get the most recent invoice index the node knows about
    function getIndex() {
        //Get the current boost index number
        $.ajax({
            url: config.indexUrl,
            type: "GET",
            contentType: "application/json; charset=utf-8",
            dataType: "json",
            error: function (xhr) {
                if (xhr.status === 403) {
                    window.location.href = "/login";
                }
            },
            success: function (data) {
                //console.log(data);
                currentInvoiceIndex = data;
                //console.log(typeof currentInvoiceIndex);
                if (typeof currentInvoiceIndex !== "number" || currentInvoiceIndex < 1) {
                    currentInvoiceIndex = 1;
                }
                getBoosts(currentInvoiceIndex, 100, true, true, false);
            }
        });
    }

    //Get all boosted podcasts
    async function getPodcasts() {
        return await $.get(config.podcastsUrl);
    }

    //Get the defined list of apps
    async function getAppList() {
        appList = await $.ajax({
            url: "/apps.json",
            type: "GET",
            contentType: "application/json; charset=utf-8",
            dataType: "json"
        });

        return appList;
    }

    //Get the defined numerology
    async function getNumerologyList() {
        numerologyList = await $.ajax({
            url: "/numerology.json",
            type: "GET",
            contentType: "application/json; charset=utf-8",
            dataType: "json"
        });

        return numerologyList;
    }

    //Render the boost info modal
    function renderBoostInfo() {
        if ($('#boostInfo').length) {
            return; // already added
        }

        const name = ucWords(config.singularName);
        const $dialog = $(`
        <div id="boostInfo" class="modal" tabindex="-1">
          <div class="modal-dialog modal-lg modal-dialog-centered">
            <div class="modal-content">
              <div class="modal-header">
                <h5 class="modal-title">${name} Info</h5>
                <button type="button" class="btn-close" data-bs-dismiss="modal" aria-label="Close"></button>
              </div>
              <div class="modal-body">
                <table class="table table-sm table-borderless">
                  <tbody></tbody>
                </table>
              </div>
              <div class="modal-footer">
                <div class="flex-fill">
                    <a id="download-tlv" href="#" target="_blank">Download TLV</a>
                </div>
                <button type="button" class="btn btn-secondary" data-bs-dismiss="modal">Close</button>
              </div>
            </div>
          </div>
        </div>`).appendTo('body');

        $dialog.on('show.bs.modal', function (ev) {
            const $target = $(ev.relatedTarget);
            const msgid = $target.closest(".outgoing_msg").data('msgid');
            const $table = $dialog.find('.modal-body table tbody');

            $table.html(`Loading ${config.singularName}...`);

            $.getJSON(`${config.listUrl}?index=${msgid}&count=1&old=true`, (result) => {
                if (!result[0]) {
                    return $table.html(`${name} not found!`);
                }

                const boost = result[0];
                let tlv = null;

                $('#download-tlv')
                    .prop('href', 'data:application/json;charset=utf-8,' + encodeURIComponent(boost.tlv))
                    .prop('download', `tlv-${msgid}.json`)

                try {
                    tlv = JSON.parse(boost.tlv);
                }
                catch (e) {
                    $table.empty()
                    $table.append('<tr><td colspan="2">Unable to parse TLV</td></tr>')
                    $table.append(
                        $('<tr>').append($('<th>').text('tlv')).append($('<td>').text(boost.tlv))
                    )
                    return
                }

                $table.empty().append(
                    Object.keys(tlv).map((key) => (
                        $('<tr>').append($('<th>').text(key)).append($('<td>').text(tlv[key]))
                    ))
                );
            });
        });
    }

    function renderReplyModal() {
        if ($('#replyModal').length) {
            return; // already added
        }

        const $dialog = $(`
        <div id="replyModal" class="modal" tabindex="-1">
          <div class="modal-dialog modal-lg modal-dialog-centered">
            <div class="modal-content">
              <form id="reply-form" class="needs-validation">
                <div class="modal-header">
                  <h5 class="modal-title">Reply to Boost</h5>
                  <button type="button" class="btn-close" data-bs-dismiss="modal" aria-label="Close"></button>
                </div>
                <div class="modal-body">
                  <div class="mb-3 row">
                    <label for="recipient-name" class="col-sm-2 col-form-label">Recipient:</label>
                    <div class="col-sm-10 col-form-label text-truncate">
                        <div id="recipient-name"></div>
                        <small id="recipient-addr" class="text-black-50"></small>
                    </div>
                  </div>
                  <div class="mb-3 row">
                    <label for="sender-name" class="col-sm-2 col-form-label">Sender:</label>
                    <div class="col-sm-10">
                      <input id="sender-name" name="sender" type="text" class="form-control" placeholder="anonymous">
                    </div>
                  </div>
                  <div class="mb-3 row">
                    <label for="sat-amt" class="col-sm-2 col-form-label">Sats:</label>
                    <div class="col-sm-10">
                      <input id="sat-amt" name="sats" type="number" class="form-control w-auto" placeholder="sats" min="1" required>
                      <div class="invalid-feedback">
                        Please enter the number of sats to send.
                      </div>
                    </div>
                  </div>
                  <div class="mb-3 row ${window.webln ? '' : 'd-none'}">
                    <label for="send-from" class="col-sm-2 col-form-label pt-0">Send from:</label>
                    <div class="col-sm-10">
                      <div class="form-check form-check-inline send-from-node-option">
                        <input class="form-check-input" type="radio" name="send-from" id="send-from-node" value="node" checked required>
                        <label class="form-check-label" for="send-from-node">Node</label>
                      </div>
                      <div class="form-check form-check-inline">
                        <input class="form-check-input" type="radio" name="send-from" id="send-from-browser" value="browser" required>
                        <label class="form-check-label" for="send-from-browser">Browser</label>
                      </div>
                    </div>
                  </div>
                  <div class="mb-3">
                    <label for="message-text" class="col-form-label">Message:</label>
                    <textarea id="message-text" name="message" class="form-control" style="height: 8em;" maxlength="500"></textarea>
                    <span id="message-chars">500</span> characters remaining
                  </div>
                </div>
                <div class="modal-footer">
                  <input id="reply-index" name="index" type="hidden" value="" required>
                  <button type="button" class="btn btn-secondary" data-bs-dismiss="modal">Close</button>
                  <button id="send-reply" class="btn btn-primary" type="button">
                    <div class="send-reply-title">
                      <svg class="me-1" xmlns="http://www.w3.org/2000/svg" height="1em" viewBox="0 0 512 512" fill="currentColor">
                        <!--! Font Awesome Free 6.4.0 by @fontawesome - https://fontawesome.com License - https://fontawesome.com/license (Commercial License) Copyright 2023 Fonticons, Inc. -->
                        <path d="M156.6 384.9L125.7 354c-8.5-8.5-11.5-20.8-7.7-32.2c3-8.9 7-20.5 11.8-33.8L24 288c-8.6 0-16.6-4.6-20.9-12.1s-4.2-16.7 .2-24.1l52.5-88.5c13-21.9 36.5-35.3 61.9-35.3l82.3 0c2.4-4 4.8-7.7 7.2-11.3C289.1-4.1 411.1-8.1 483.9 5.3c11.6 2.1 20.6 11.2 22.8 22.8c13.4 72.9 9.3 194.8-111.4 276.7c-3.5 2.4-7.3 4.8-11.3 7.2v82.3c0 25.4-13.4 49-35.3 61.9l-88.5 52.5c-7.4 4.4-16.6 4.5-24.1 .2s-12.1-12.2-12.1-20.9V380.8c-14.1 4.9-26.4 8.9-35.7 11.9c-11.2 3.6-23.4 .5-31.8-7.8zM384 168a40 40 0 1 0 0-80 40 40 0 1 0 0 80z"/>
                      </svg>
                      Boost
                    </div>
                    <div class="send-reply-loading">
                      <span class="spinner me-1"></span>
                      Boosting
                    </div>
                  </button>
                </div>
              </form>
            </div>
          </div>
        </div>`).appendTo('body');

        $dialog.on('show.bs.modal', function (ev) {
            // reset form
            const data = $(ev.relatedTarget).closest('div[data-msgid]').data();
            $('#reply-index').val(data.index);

            $('#recipient-addr').empty();

            if (data.replySender) {
                $('#recipient-name').text(data.replySender);
                $('#recipient-addr').text(data.replyAddress);
            }
            else {
                $('#recipient-name').text(data.replyAddress);
            }

            $('#sender-name').val(window.localStorage.getItem('lastSender') || '');

            const lastWallet = window.localStorage.getItem('lastWallet');
            const nodeRepliesEnabled = !!(settings && settings.node_replies_enabled);

            $('.send-from-node-option').toggleClass('d-none', !nodeRepliesEnabled);

            if (!nodeRepliesEnabled) {
                $('#send-from-node').prop('checked', false);
                $('#send-from-browser').prop('checked', true);
            }
            else if (lastWallet && window.webln) {
                $('#send-from-node').prop('checked', lastWallet == 'node')
                $('#send-from-browser').prop('checked', lastWallet == 'browser')
            }
            else {
                $('#send-from-node').prop('checked', true);
                $('#send-from-browser').prop('checked', false);
            }

            $('#sat-amt, #message-text').val('');

            $('#message-chars').text(
                $('#message-text').prop('maxLength')
            );

            $('#send-reply').removeClass('loading').prop('disabled', false);
            $('#reply-form').removeClass('was-validated');
        });

        $('#message-text').on('change keydown keyup', function () {
            // update X characters remaining count
            $('#message-chars').text(this.maxLength - this.value.length);
        });

        $('#send-reply').click(async function (event) {
            // validate form
            const $form = $('#reply-form');
            const valid = $form[0].checkValidity()

            $form.addClass('was-validated');

            if (!valid) {
                return;
            }

            // remember sender name for next time
            window.localStorage.setItem('lastSender', $('#sender-name').val());
            window.localStorage.setItem('lastWallet', $form.find('input[name="send-from"]:checked').val());

            // send reply boost
            $('#send-reply').addClass('loading').prop('disabled', true);

            if ($('#send-from-browser:checked').length) { //browser boost
                const index = $form.find('#reply-index').val();
                const boost = $(`div[data-msgid=${index}]`).data();
                const reply = {
                    'sender' : $form.find('#sender-name').val(),
                    'sats'   : $form.find('#sat-amt').val(),
                    'message': $form.find('#message-text').val(),
                };

                try {
                    await sendBrowserReplyBoost(boost, reply);
                }
                catch (err) {
                    alert(err.responseText || err);
                    $('#send-reply').removeClass('loading').prop('disabled', false);
                    return;
                }

                // the payment is sent, so never offer to send it again from here on
                renderReplyButton(index, true);

                try {
                    await $.post(`/api/v1/mark_replied`, { 'index': index });
                }
                catch (err) {
                    const reason = err.responseText || err.statusText || err;
                    alert(`Your reply was sent, but Helipad could not mark this boost as replied: ${reason}\n\nDo not send it again.`);
                }

                setTimeout(() => $dialog.modal('hide'), 1000);
            }
            else { //node boost
                $.post(`/api/v1/reply`, $form.serialize()).then(result => {
                    if (!result.success) {
                        $('#send-reply').removeClass('loading').prop('disabled', false);
                        return alert(result.message);
                    }

                    // mark boost as replied
                    const { data: { payment_info: { reply_to_idx } } } = result;
                    renderReplyButton(reply_to_idx, true);

                    setTimeout(() => $dialog.modal('hide'), 1000);
                }).fail(req => {
                    alert(req.responseText);
                    $('#send-reply').removeClass('loading').prop('disabled', false);
                });
            }
        });
    }

    async function sendBrowserReplyBoost(boost, reply) {
        const params = {
            destination: '',
            amount: reply.sats,
            customRecords: {
                '7629169': JSON.stringify({
                    'action': 'boost',
                    'app_name': 'Helipad',
                    'app_version': $('#helipad-version').text(),
                    'podcast': boost.podcast,
                    'episode': boost.episode,
                    'reply_address': nodeInfo.node_pubkey,
                    'reply_custom_key': null,
                    'reply_custom_value': null,
                    'sender_name': reply.sender || 'Anonymous',
                    'message':  reply.message || '',
                    'value_msat': reply.sats * 1000,
                    'value_msat_total': reply.sats * 1000,
                }),
            },
        };

        if (boost.replyAddress.indexOf('@') !== -1) { // keysend address
            const keysendInfo = await resolveKeysendAddress(boost.replyAddress);

            params.destination = keysendInfo.pubkey;

            for (let data of keysendInfo.customData) {
                params.customRecords[data.customKey] = data.customValue;
            }
        }
        else { // normal pubkey/custom value
            params.destination = boost.replyAddress;

            if (boost.replyCustomKey && boost.replyCustomValue) {
                params.customRecords[boost.replyCustomKey] = boost.replyCustomValue;
            }
        }

        await window.webln.enable();

        return await window.webln.keysend(params);
    }

    function renderReplyButton(index, replySent) {
        let className = 'btn-outline-primary';
        let title = 'Reply';
        let icon = `<svg class="me-1" xmlns="http://www.w3.org/2000/svg" height="1em" viewBox="0 0 512 512" fill="currentColor"><!--!Font Awesome Free 6.5.1 by @fontawesome - https://fontawesome.com License - https://fontawesome.com/license/free Copyright 2024 Fonticons, Inc.--><path d="M205 34.8c11.5 5.1 19 16.6 19 29.2v64H336c97.2 0 176 78.8 176 176c0 113.3-81.5 163.9-100.2 174.1c-2.5 1.4-5.3 1.9-8.1 1.9c-10.9 0-19.7-8.9-19.7-19.7c0-7.5 4.3-14.4 9.8-19.5c9.4-8.8 22.2-26.4 22.2-56.7c0-53-43-96-96-96H224v64c0 12.6-7.4 24.1-19 29.2s-25 3-34.4-5.4l-160-144C3.9 225.7 0 217.1 0 208s3.9-17.7 10.6-23.8l160-144c9.4-8.5 22.9-10.6 34.4-5.4z"/></svg>`;

        if (replySent) {
            className = 'btn-link text-primary';
            title = 'Replied';
            icon = `<svg class="me-1" xmlns="http://www.w3.org/2000/svg" height="1em" viewBox="0 0 448 512" fill="currentColor"><!--!Font Awesome Free 6.5.1 by @fontawesome - https://fontawesome.com License - https://fontawesome.com/license/free Copyright 2024 Fonticons, Inc.--><path d="M438.6 105.4c12.5 12.5 12.5 32.8 0 45.3l-256 256c-12.5 12.5-32.8 12.5-45.3 0l-128-128c-12.5-12.5-12.5-32.8 0-45.3s32.8-12.5 45.3 0L160 338.7 393.4 105.4c12.5-12.5 32.8-12.5 45.3 0z"/></svg>`;
        }

        $('div.outgoing_msg[data-msgid=' + index + '] .reply-to-boost-div').html(`
            <a
                href="#"
                class="reply-to-boost btn btn-sm ${className} position-relative d-inline-flex align-items-center"
                data-bs-toggle="modal"
                data-bs-target="#replyModal"
            >
                ${icon} ${title}
            </a>
        `);
    }

    function renderFetchMetadataButton(index) {
        const loadingIcon = `<svg class="me-1 spin" xmlns="http://www.w3.org/2000/svg" height="1em" viewBox="0 0 512 512" fill="currentColor"><!--!Font Awesome Free v6.7.2 by @fontawesome - https://fontawesome.com License - https://fontawesome.com/license/free Copyright 2025 Fonticons, Inc.--><path d="M304 48a48 48 0 1 0 -96 0 48 48 0 1 0 96 0zm0 416a48 48 0 1 0 -96 0 48 48 0 1 0 96 0zM48 304a48 48 0 1 0 0-96 48 48 0 1 0 0 96zm464-48a48 48 0 1 0 -96 0 48 48 0 1 0 96 0zM142.9 437A48 48 0 1 0 75 369.1 48 48 0 1 0 142.9 437zm0-294.2A48 48 0 1 0 75 75a48 48 0 1 0 67.9 67.9zM369.1 437A48 48 0 1 0 437 369.1 48 48 0 1 0 369.1 437z"/></svg>`;
        const icon = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 448 512" class="me-1" height="1em" fill="currentColor"><!--!Font Awesome Free v7.1.0 by @fontawesome - https://fontawesome.com License - https://fontawesome.com/license/free Copyright 2026 Fonticons, Inc.--><path d="M256 32c0-17.7-14.3-32-32-32s-32 14.3-32 32l0 210.7-41.4-41.4c-12.5-12.5-32.8-12.5-45.3 0s-12.5 32.8 0 45.3l96 96c12.5 12.5 32.8 12.5 45.3 0l96-96c12.5-12.5 12.5-32.8 0-45.3s-32.8-12.5-45.3 0L256 242.7 256 32zM64 320c-35.3 0-64 28.7-64 64l0 32c0 35.3 28.7 64 64 64l320 0c35.3 0 64-28.7 64-64l0-32c0-35.3-28.7-64-64-64l-46.9 0-56.6 56.6c-31.2 31.2-81.9 31.2-113.1 0L110.9 320 64 320zm304 56a24 24 0 1 1 0 48 24 24 0 1 1 0-48z"/></svg>`;
        const $div = $('div.outgoing_msg[data-msgid=' + index + '] .reply-to-boost-div');

        $div.html(`
            <a
                href="#"
                class="fetch-metadata btn btn-sm btn-outline-primary position-relative d-inline-flex align-items-center ms-2"
                title="Fetch metadata"
            >
                ${icon} Fetch metadata
            </a>
        `);

        const setLoading = (btn, loading) => {
            btn.prop('disabled', loading);
            btn.html(`${loading ? loadingIcon : icon} ${loading ? 'Fetching...' : 'Fetch metadata'}`);
        }

        // Attach click handler
        $div.find('.fetch-metadata').click(function(e) {
            e.preventDefault();
            const $btn = $(this);

            // Disable button and show loading state
            setLoading($btn, true);

            $.ajax({
                url: '/api/v1/fetch_metadata/' + index,
                type: 'POST',
                contentType: 'application/json; charset=utf-8',
                error: function(xhr) {
                    if (xhr.status === 403) {
                        window.location.href = "/login";
                        return;
                    }

                    let errorMsg = 'Failed to fetch metadata';
                    if (xhr.responseJSON && xhr.responseJSON.message) {
                        errorMsg = xhr.responseJSON.message;
                    }

                    alert(errorMsg);
                    setLoading($btn, false);
                },
                success: function(data) {
                    if (data.success && data.boost) {
                        // Remove the old boost from display
                        $('div.outgoing_msg[data-msgid=' + index + ']').remove();

                        // Remove from messageIds array
                        const idx = messageIds.indexOf(index);
                        if (idx > -1) {
                            messageIds.splice(idx, 1);
                        }

                        // Re-render the boost with new data
                        renderBoosts([data.boost], 0, false, false);
                    } else {
                        alert(data.message || 'Failed to fetch metadata');
                        setLoading($btn, false);
                    }
                }
            });
        });
    }

    function renderFilters() {
        try {
            filters = JSON.parse(sessionStorage.getItem(config.filterName)) || {};
        } catch {}

        if (filters.podcast) {
            $('#filter-podcasts button').text(`Filtering by `).append($('<b>').text(filters.podcast));
            $('#inbox-filters').removeClass('d-none')
            $('.filter a').addClass('text-danger')
            $('.clear-filters').removeClass('d-none')
        }

        $('.filter a').click((ev) => {
            ev.preventDefault();
            $('#inbox-filters').toggleClass('d-none')
        });

        $('#filter-podcasts').on('show.bs.dropdown', async (ev) => {
            const podcasts = await getPodcasts();

            $dropdown = $(ev.currentTarget).find('.dropdown-menu').empty();

            if (filters.podcast) {
                $dropdown.append(
                    $('<a class="dropdown-item" href="#"></a>').text("Clear podcast filter").data('value', null),
                    '<div class="dropdown-divider"></div>'
                );
            }

            $dropdown.append(podcasts.map(
                name => $('<a class="dropdown-item" href="#"></a>').text(name).data('value', name).prepend(name == filters.podcast ? "&#10004;" : '')
            ));

            $dropdown.find('.dropdown-item').click(ev => {
                filters.podcast = $(ev.target).data('value');

                if (filters.podcast) {
                    $('#filter-podcasts button').text(`Filtering by `).append($('<b>').text(filters.podcast));
                    $('.filter a').addClass('text-danger')
                }
                else {
                    $('#filter-podcasts button').text(`Filter by podcast`);
                    $('.filter a').removeClass('text-danger')
                }

                $('.clear-filters').toggleClass('d-none', filters.podcast === null);

                inbox.empty();
                $dropdown.empty();
                getIndex();
                sessionStorage.setItem(config.filterName, JSON.stringify(filters));
            });
        });

        $('.clear-filters').on('click', async (ev) => {
            filters.podcast = null;

            $('.filter a').removeClass('text-danger')
            $('#filter-podcasts button').text(`Filter by podcast`);
            $('.clear-filters').addClass('d-none');
            $('#inbox-filters').toggleClass('d-none');

            inbox.empty();
            $('#filter-podcasts .dropdown-menu').empty();

            getIndex();
            sessionStorage.setItem(config.filterName, JSON.stringify(filters));
        });
    }

    //Build the UI with the page loads
    async function initPage() {
        setConfig();
        renderReplyModal();
        //Get starting balance and index number
        await getNodeInfo();
        await getSettings();
        await getAppList();
        await getNumerologyList();
        renderBoostInfo();
        renderFilters();
        initWebsocket();
        initNostr();
        getIndex();
    }

    function setConfig() {
        const pathname = window.location.pathname;

        if (pathname == "/") {
            config.listUrl = '/api/v1/boosts';
            config.listType = 'boosts';
            config.singularName = 'boost';
            config.pluralName = 'boosts';
        }
        else if (pathname == "/streams") {
            config.listUrl = '/api/v1/streams';
            config.listType = 'streams';
            config.singularName = 'stream';
            config.pluralName = 'streams';
        }
        else if (pathname == "/sent") {
            config.listUrl = '/api/v1/sent';
            config.listType = 'sent';
            config.indexUrl = '/api/v1/sent_index';
            config.podcastsUrl = '/api/v1/sent_podcasts';
            config.singularName = 'sent boost';
            config.pluralName = 'sent boosts';
            config.filterName = 'sent_filters';
            config.effects = false;
        }
    }

    //Initialize the page
    initPage();

    //Load more messages handler
    $(document).on('click', 'div.loadmore a', function () {
        var old = true;
        let boostIndex = $('div.outgoing_msg:last').data('msgid');
        if (typeof boostIndex === "undefined") {
            return false;
        }

        boostIndex = boostIndex;
        if (boostIndex < 1) {
            boostIndex = 1;
            max = boostIndex
            old = false;
        }

        getBoosts(boostIndex, 100, false, old, false);

        return false;
    });

    //Boost GIF expand/collapse handler
    $(document).on('click', '.boost-gif-toggle', function () {
        toggleBoostGif($(this));
        return false;
    });

    //Boost and node info checker
    setInterval(async function () {
        if ($('div.outgoing_msg').length === 0) {
            getIndex();
        } else {
            getBoosts(currentInvoiceIndex, 20, true, false, true);
        }
    }, 7000);

    //Timestamp refresher
    setInterval(function () {
        updateTimestamps();
    }, 60000);

});
