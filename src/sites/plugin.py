# Runs inside yt-dlp, which Vitral keeps open: starting it takes seconds, and answering
# once it is open takes one. Each line of stdin is a question, and each line of stdout
# its answer, both in JSON.
# SPDX-License-Identifier: GPL-3.0-or-later

import json
import os
import sys

from yt_dlp.extractor.common import InfoExtractor
from yt_dlp.networking import Request
from yt_dlp.networking.exceptions import HTTPError

# YouTube gives the videos to this client without a JavaScript puzzle, which takes seconds.
# The HLS list is one more request, and only live videos need it: those go the full way.
FAST = {'youtube': {'player_client': ['visionos'], 'skip': ['hls']}}


class VitralServeIE(InfoExtractor):
    _VALID_URL = r'vitral:serve$'

    def _real_extract(self, url):
        self._downloader.params['ignoreerrors'] = False
        self._say({'ready': True})
        for line in sys.stdin.buffer:
            self._say(self._answer(json.loads(line)))
        # Vitral is gone.
        os._exit(0)

    def _say(self, message):
        sys.stdout.buffer.write(json.dumps(message).encode() + b'\n')
        sys.stdout.buffer.flush()

    def _answer(self, question):
        ways = [{}]
        if question['fast'] and 'youtu' in question['url']:
            ways = [FAST, FAST, {}]
        for way in ways:
            self._downloader.params['extractor_args'] = way
            try:
                info = self._downloader.extract_info(question['url'], download=False)
                if way and self._is_refused(info):
                    # YouTube refuses the videos of some visitors. Without cookies, this
                    # is a new one.
                    self._downloader.cookiejar.clear()
                    continue
                return {'video': json.dumps(self._downloader.sanitize_info(info))}
            except Exception as error:
                answer = {'error': str(error)}
        return answer

    def _is_refused(self, info):
        video = (info.get('requested_formats') or [info])[0]
        if video.get('protocol') != 'https':
            return False
        headers = {**(video.get('http_headers') or {}), 'Range': 'bytes=0-0'}
        try:
            self._downloader.urlopen(Request(video['url'], headers=headers)).close()
        except HTTPError as error:
            return error.status == 403
        except Exception:
            # libmpv will say what is wrong.
            pass
        return False
