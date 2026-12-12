 - **Fedora / RHEL / Arch / other distros (portable OpenSSL key):**
    Keep the private key protected under `/root/mok`, and store the public `.der` certificate in a user-readable directory (such as `/etc/nvdriver`) so `./install.sh`'s non-root `mokutil --test-key` enrollment check can read it:
    ```sh
    sudo install -d -m 700 /root/mok
    sudo install -d -m 755 /etc/nvdriver
    sudo openssl req -new -x509 -newkey rsa:2048 \
      -keyout /root/mok/MOK.priv -outform DER -out /etc/nvdriver/MOK.der \
      -nodes -days 36500 -subj "/CN=nvdriver MOK/"
    sudo chmod 600 /root/mok/MOK.priv
    sudo chmod 644 /etc/nvdriver/MOK.der
    sudo mokutil --import /etc/nvdriver/MOK.der
    ```
    Then pass those key paths when installing in Step 4:
    ```sh
    MOK_PRIV=/root/mok/MOK.priv MOK_DER=/etc/nvdriver/MOK.der ./install.sh

