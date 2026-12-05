import { useEffect, useState } from "react";

import { api } from "@shared/api";
import { ChatView } from "./view";

export function ChatScreen({ onSettings }: { onSettings: () => void }) {
  const [keySaved, setKeySaved] = useState(false);
  const [keyKnown, setKeyKnown] = useState(false);

  useEffect(() => {
    void api
      .keyStatus()
      .then((status) => {
        setKeySaved(status.saved);
        setKeyKnown(true);
      })
      .catch(() => setKeyKnown(true));
  }, []);

  return <ChatView keySaved={keySaved} keyKnown={keyKnown} onSettings={onSettings} />;
}
