# Runs inside yt-dlp, which Vitral keeps open: starting it takes seconds, and answering
# once it is open takes one. Each line of stdin is a question, and each line of stdout
# its answer, both in JSON.
# SPDX-License-Identifier: GPL-3.0-or-later

import json
import os
import sys
from pathlib import Path

from yt_dlp.cookies import YoutubeDLCookieJar
from yt_dlp.extractor.common import InfoExtractor
from yt_dlp.networking import Request
from yt_dlp.networking.exceptions import HTTPError

# YouTube gives the videos to this client without a JavaScript puzzle, which takes seconds.
# The HLS list is one more request, and only live videos need it: those go the full way.
FAST = {'youtube': {'player_client': ['visionos'], 'skip': ['hls']}}

# YouTube gives some visitors only small pieces of a video, and refuses what libmpv asks
# for: this much at once. Another visitor may have better luck.
PIECE = 'bytes=0-10485759'
VISITORS = 4
# The visitor that YouTube accepted last, so the next time starts with it.
COOKIES = Path(__file__).parents[3] / 'youtube-cookies.txt'


class VitralServeIE(InfoExtractor):
    _VALID_URL = r'vitral:serve$'
    _is_kept = False

    def _real_extract(self, url):
        self._downloader.params['ignoreerrors'] = False
        self._recall_visitor()
        self._say({'ready': True})
        for line in sys.stdin.buffer:
            self._say(self._answer(json.loads(line)))
        # Vitral is gone.
        os._exit(0)

    def _say(self, message):
        sys.stdout.buffer.write(json.dumps(message).encode() + b'\n')
        sys.stdout.buffer.flush()

    def _answer(self, question):
        if question['fast'] and 'youtu' in question['url']:
            for _ in range(VISITORS):
                info, _error = self._extract(question['url'], FAST)
                if not info:
                    break
                if not self._is_refused(info):
                    self._keep_visitor()
                    return {'video': json.dumps(info)}
                # Without cookies, YouTube takes this for someone new.
                self._downloader.cookiejar.clear()
                self._is_kept = False
        info, error = self._extract(question['url'], {})
        return {'video': json.dumps(info)} if info else {'error': error}

    def _extract(self, url, way):
        self._downloader.params['extractor_args'] = way
        try:
            info = self._downloader.extract_info(url, download=False)
            return self._downloader.sanitize_info(info), None
        except Exception as error:
            return None, str(error)

    def _recall_visitor(self):
        try:
            self._downloader.cookiejar.load(str(COOKIES))
        except Exception:
            # There is none yet, or the file is damaged: YouTube gives another.
            self._downloader.cookiejar.clear()

    def _keep_visitor(self):
        if self._is_kept:
            return
        self._is_kept = True
        try:
            jar = YoutubeDLCookieJar(str(COOKIES))
            for cookie in self._downloader.cookiejar:
                if cookie.domain.lstrip('.') in ('youtube.com', 'www.youtube.com'):
                    jar.set_cookie(cookie)
            jar.save()
        except Exception:
            # It only saves time.
            pass

    def _is_refused(self, info):
        video = (info.get('requested_formats') or [info])[0]
        if video.get('protocol') != 'https':
            return False
        headers = {**(video.get('http_headers') or {}), 'Range': PIECE}
        try:
            self._downloader.urlopen(Request(video['url'], headers=headers)).close()
        except HTTPError as error:
            return error.status == 403
        except Exception:
            # libmpv will say what is wrong.
            pass
        return False
